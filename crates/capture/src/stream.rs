//! The PipeWire thread: negotiate raw 32-bit video, copy each buffer into a [`Frame`].

use std::os::fd::OwnedFd;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use gui_ssh_geometry::Size;
use pipewire as pw;
use pw::spa;
use pw::spa::param::video::{VideoFormat, VideoInfoRaw};
use pw::spa::pod::Pod;
use tokio::sync::{oneshot, watch};

use crate::{Frame, PixelOrder};

struct State {
    info: Option<VideoInfoRaw>,
    tx: watch::Sender<Option<Arc<Frame>>>,
    seq: u64,
    warned_unmapped: bool,
}

/// Thread body. Reports setup success or failure through `ready`, then runs until `quit`.
pub(crate) fn run(
    fd: OwnedFd,
    node_id: u32,
    tx: watch::Sender<Option<Arc<Frame>>>,
    ready: oneshot::Sender<Result<()>>,
    quit: pw::channel::Receiver<()>,
) {
    pw::init();
    let mainloop = match pw::main_loop::MainLoopRc::new(None) {
        Ok(l) => l,
        Err(e) => {
            let _ = ready.send(Err(anyhow!("PipeWire main loop: {e}")));
            return;
        }
    };
    let weak = mainloop.downgrade();
    let _quit = quit.attach(mainloop.loop_(), move |()| {
        if let Some(l) = weak.upgrade() {
            l.quit();
        }
    });
    match connect(&mainloop, fd, node_id, tx) {
        Ok((_stream, _listener)) => {
            let _ = ready.send(Ok(()));
            mainloop.run();
        }
        Err(e) => {
            let _ = ready.send(Err(e));
        }
    }
}

type Connected = (pw::stream::StreamRc, pw::stream::StreamListener<State>);

fn connect(
    mainloop: &pw::main_loop::MainLoopRc,
    fd: OwnedFd,
    node_id: u32,
    tx: watch::Sender<Option<Arc<Frame>>>,
) -> Result<Connected> {
    let context = pw::context::ContextRc::new(mainloop, None).map_err(|e| anyhow!("PipeWire context: {e}"))?;
    let core = context.connect_fd_rc(fd, None).map_err(|e| anyhow!("PipeWire connect: {e}"))?;
    let stream = pw::stream::StreamRc::new(
        core,
        "gui-ssh",
        pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )
    .map_err(|e| anyhow!("PipeWire stream: {e}"))?;

    let state = State { info: None, tx, seq: 0, warned_unmapped: false };
    let listener = stream
        .add_local_listener_with_user_data(state)
        .state_changed(|_, _, old, new| tracing::debug!(?old, ?new, "capture stream state"))
        .param_changed(on_param_changed)
        .process(on_process)
        .register()
        .map_err(|e| anyhow!("PipeWire listener: {e}"))?;

    let format = format_pod()?;
    let mut params = [Pod::from_bytes(&format).ok_or_else(|| anyhow!("bad format pod"))?];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node_id),
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(|e| anyhow!("PipeWire stream connect: {e}"))?;
    Ok((stream, listener))
}

fn on_param_changed(_: &pw::stream::Stream, state: &mut State, id: u32, param: Option<&Pod>) {
    let Some(param) = param else { return };
    if id != spa::param::ParamType::Format.as_raw() {
        return;
    }
    let mut info = VideoInfoRaw::new();
    if info.parse(param).is_ok() {
        tracing::info!(format = ?info.format(), size = ?info.size(), "capture format negotiated");
        state.info = Some(info);
    }
}

fn on_process(stream: &pw::stream::Stream, state: &mut State) {
    let Some(mut buffer) = stream.dequeue_buffer() else { return };
    let Some(info) = state.info else { return };
    let order = match info.format() {
        VideoFormat::BGRx | VideoFormat::BGRA => PixelOrder::Bgrx,
        VideoFormat::RGBx | VideoFormat::RGBA => PixelOrder::Rgbx,
        _ => return,
    };
    let datas = buffer.datas_mut();
    let Some(data) = datas.first_mut() else { return };
    let (offset, size, stride) = {
        let chunk = data.chunk();
        (chunk.offset() as usize, chunk.size() as usize, chunk.stride())
    };
    if size == 0 {
        return; // cursor-only or empty update
    }
    let Some(bytes) = data.data() else {
        if !state.warned_unmapped {
            tracing::warn!("capture buffer is not memory-mapped (DMA-BUF?); frames are skipped");
            state.warned_unmapped = true;
        }
        return;
    };
    let (width, height) = (info.size().width, info.size().height);
    let stride = if stride > 0 { stride as usize } else { width as usize * 4 };
    let Some(pixels) = pack_rows(bytes.get(offset..).unwrap_or_default(), width, height, stride) else {
        return;
    };
    state.seq += 1;
    let frame = Frame { size: Size::new(width, height), order, pixels, seq: state.seq };
    state.tx.send_replace(Some(Arc::new(frame)));
}

/// Copies `height` rows of `width * 4` bytes out of a buffer with row pitch `stride`.
pub(crate) fn pack_rows(src: &[u8], width: u32, height: u32, stride: usize) -> Option<Vec<u8>> {
    let row = width as usize * 4;
    if stride < row || height == 0 || src.len() < stride * (height as usize - 1) + row {
        return None;
    }
    let mut out = Vec::with_capacity(row * height as usize);
    for r in 0..height as usize {
        out.extend_from_slice(&src[r * stride..r * stride + row]);
    }
    Some(out)
}

/// EnumFormat offering 32-bit raw video without DMA-BUF modifiers, so buffers arrive as
/// shared memory we can read directly.
fn format_pod() -> Result<Vec<u8>> {
    use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
    use spa::utils::{Fraction, Rectangle};
    let obj = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
        spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        spa::pod::property!(
            FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA
        ),
        spa::pod::property!(
            FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            Rectangle { width: 1920, height: 1080 },
            Rectangle { width: 1, height: 1 },
            Rectangle { width: 8192, height: 8192 }
        ),
        spa::pod::property!(
            FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            Fraction { num: 30, denom: 1 },
            Fraction { num: 0, denom: 1 },
            Fraction { num: 1000, denom: 1 }
        ),
    );
    let bytes = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(obj),
    )
    .map_err(|e| anyhow!("serialize format pod: {e:?}"))?
    .0
    .into_inner();
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::pack_rows;

    #[test]
    fn pack_rows_drops_row_padding() {
        // 2x2 pixels, stride 12 (4 bytes of padding per row).
        let src: Vec<u8> = (0..24).collect();
        let packed = pack_rows(&src, 2, 2, 12).unwrap();
        assert_eq!(packed, [0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19]);
    }

    #[test]
    fn pack_rows_rejects_short_buffers() {
        assert!(pack_rows(&[0; 15], 2, 2, 8).is_none());
        assert!(pack_rows(&[0; 64], 4, 2, 8).is_none(), "stride shorter than a row");
    }
}
