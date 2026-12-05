import assert from "node:assert/strict";
import { test } from "node:test";
import { isPreviewUrl } from "./bridge.ts";

await test("only a session's local preview address counts as one", () => {
  for (const url of [
    "http://a1b2c3.localhost:41000/",
    "http://a1b2c3.localhost:41000/some/page?x=1",
  ]) {
    assert.ok(isPreviewUrl(url), url);
  }
  for (const url of [
    "https://a1b2c3.localhost:41000/",
    "http://localhost:41000/",
    "http://example.com/",
    "http://a1b2c3.localhost.example.com/",
    "http://user:secret@a1b2c3.localhost:41000/",
    "file:///etc/passwd",
    "javascript:alert(1)",
    "not a url",
  ]) {
    assert.ok(!isPreviewUrl(url), url);
  }
});
