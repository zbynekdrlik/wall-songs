import { test as base, expect, Page } from "@playwright/test";
import { readFileSync } from "fs";
import { join } from "path";
import { Service } from "./service";

const version = /^version = "([^"]+)"/m.exec(
  readFileSync(join(__dirname, "../../Cargo.toml"), "utf8"),
)![1];

/** Everything the browser complains about on the page. */
function complaints(page: Page): string[] {
  const all: string[] = [];
  page.on("console", (message) => {
    if (["error", "warning"].includes(message.type())) {
      all.push(`${message.type()}: ${message.text()}`);
    }
  });
  page.on("pageerror", (error) => all.push(`exception: ${error.message}`));
  page.on("response", (answer) => {
    if (answer.status() >= 400) all.push(`${answer.status()} ${answer.url()}`);
  });
  return all;
}

const test = base.extend<{ service: Service }>({
  service: async ({}, use) => {
    const service = new Service(18941);
    service.start();
    await expect(async () => {
      expect((await service.status()).engine.pictures).toBeGreaterThan(0);
    }).toPass({ timeout: 60_000 });
    await use(service);
    await service.remove();
  },
});

/** The number in a row of the table. */
async function numberIn(page: Page, row: string): Promise<number> {
  const value = page.locator("dl div", { hasText: row }).locator("dd");
  return Number((await value.textContent())!.replace(/\D/g, ""));
}

test("the page shows the version and what the engine does", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);

  await expect(page.getByTestId("version")).toHaveText(`v${version}`);
  expect((await service.status()).version).toBe(version);
  // It draws, but NDI is not there: said in the headline, with the reason and the way out.
  await expect(page.getByTestId("state")).toContainText("Kreslí, ale nevysiela");
  await expect(page.getByTestId("state")).toContainText("Install NDI 6 Runtime");
  await expect(page.getByTestId("state")).toHaveClass("state attention");
  await expect(page.getByTestId("rows")).toContainText("900 Narodil sa Kristus Pán (ukážka)");
  await expect(page.getByTestId("rows")).toContainText("640 × 360, 30 za sekundu");

  // The numbers move without a reload.
  const before = await numberIn(page, "Nakreslené");
  await expect.poll(() => numberIn(page, "Nakreslené")).toBeGreaterThan(before);

  await expect(page.locator('link[rel="icon"]')).toHaveCount(1);
  expect(heard).toEqual([]);
});

test("the engine draws on when the page is closed", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(page.getByTestId("state")).toContainText("Kreslí");
  const open = await service.status();
  expect(heard).toEqual([]);
  await page.close();

  await expect
    .poll(async () => (await service.status()).engine.pictures)
    .toBeGreaterThan(open.engine.pictures + 30);
  const closed = await service.status();
  expect(closed.engine.state).toBe("drawing");
  expect(closed.uptime_s, "it was not started again").toBeGreaterThanOrEqual(open.uptime_s);
});

test("the page says when the service is gone and comes back with it", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(page.getByTestId("state")).toContainText("Kreslí");

  await service.stop();
  await expect(page.getByTestId("state")).toHaveText("Služba neodpovedá");
  await expect(page.getByTestId("state")).toHaveClass("state bad");
  service.start();
  await expect(page.getByTestId("state")).toContainText("Kreslí, ale nevysiela");

  // Chrome itself writes a line for every attempt while nobody listens; nothing else may appear.
  const refused = /^error: WebSocket connection to .* failed: .*ERR_CONNECTION_REFUSED/;
  expect(heard.filter((line) => !refused.test(line))).toEqual([]);
});
