import assert from "node:assert/strict";
import { test } from "node:test";
import { isPreviewUrl, isPullRequestUrl } from "./bridge.ts";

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

await test("only a pull request's address counts as one", () => {
  for (const url of [
    "https://github.com/example/project/pull/7",
    "https://github.example.com/team/repo/pull/123/",
  ]) {
    assert.ok(isPullRequestUrl(url), url);
  }
  for (const url of [
    "http://github.com/example/project/pull/7",
    "https://github.com/example/project",
    "https://github.com/example/project/pull/7/files",
    "https://user:secret@github.com/example/project/pull/7",
    "javascript:alert(1)",
  ]) {
    assert.ok(!isPullRequestUrl(url), url);
  }
});
