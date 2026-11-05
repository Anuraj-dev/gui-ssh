// Token hand-off in the Viewer: fragment -> sessionStorage, fragment stripped, /ws URL.
import assert from "node:assert/strict";
import { test } from "node:test";
import { loadToken, tokenFromHash, wsUrl } from "../dist/auth.js";

function env(hash, stored) {
  const store = new Map(stored === undefined ? [] : [["gui-ssh-token", stored]]);
  const replaced = [];
  return {
    store,
    replaced,
    location: { hash, pathname: "/", search: "?a=1" },
    storage: { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, v) },
    history: { replaceState: (...args) => replaced.push(args) },
  };
}

test("parses the token from a fragment", () => {
  assert.equal(tokenFromHash("#token=abc123"), "abc123");
  assert.equal(tokenFromHash("#x=1&token=abc123"), "abc123");
  assert.equal(tokenFromHash("token=abc123"), "abc123");
});

test("no token in the fragment means none", () => {
  for (const hash of ["", "#", "#token=", "#other=1", "#tokens=abc"]) {
    assert.equal(tokenFromHash(hash), undefined, hash);
  }
});

test("a fragment token is stored and the fragment is stripped", () => {
  const e = env("#token=abc123");
  assert.equal(loadToken(e), "abc123");
  assert.equal(e.store.get("gui-ssh-token"), "abc123");
  assert.deepEqual(e.replaced, [[null, "", "/?a=1"]]);
});

test("a fresh fragment token replaces the stored one", () => {
  const e = env("#token=new", "old");
  assert.equal(loadToken(e), "new");
  assert.equal(e.store.get("gui-ssh-token"), "new");
});

test("without a fragment the stored token is used and the URL is left alone", () => {
  const e = env("", "stored");
  assert.equal(loadToken(e), "stored");
  assert.deepEqual(e.replaced, []);
});

test("no fragment and nothing stored means no token", () => {
  assert.equal(loadToken(env("")), undefined);
});

test("blocked storage does not lose a fragment token", () => {
  const e = env("#token=abc123");
  e.storage = {
    getItem: () => { throw new Error("blocked"); },
    setItem: () => { throw new Error("blocked"); },
  };
  assert.equal(loadToken(e), "abc123");
  assert.equal(loadToken(Object.assign(env(""), { storage: e.storage })), undefined);
});

test("the token goes on the /ws URL, encoded", () => {
  assert.equal(wsUrl("localhost:7878", "abc"), "ws://localhost:7878/ws?token=abc");
  assert.equal(wsUrl("localhost:7878", "a&b"), "ws://localhost:7878/ws?token=a%26b");
});
