import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "tests",
  timeout: 90_000,
  // The service draws on a software graphics card in CI: one at a time.
  workers: 1,
  // A software card needs a while for the first picture.
  expect: { timeout: 30_000 },
});
