import { test as base, expect, Page } from "@playwright/test";
import { freePort, Service, Site } from "./service";

/** Everything the browser complains about on the page. */
export function complaints(page: Page): string[] {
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

export async function drawing(service: Service) {
  await expect(async () => {
    expect((await service.status()).engine.pictures).toBeGreaterThan(0);
  }).toPass({ timeout: 60_000 });
}

export const test = base.extend<{ idle: Service; service: Service; site: Site }>({
  /** Not started yet. */
  idle: async ({}, use) => {
    const service = new Service(await freePort());
    await use(service);
    await service.remove();
  },
  /** An AbleSet and a Presenter that the service follows. */
  site: async ({ idle }, use) => {
    const site = new Site();
    const url = await site.start();
    idle.configure(`[ableset]\nurl = "${url}"\n[presenter]\nurl = "${url}"\nlibrary = "TEST"\n`);
    await use(site);
    await site.stop();
  },
  service: async ({ idle }, use) => {
    idle.start();
    await drawing(idle);
    await use(idle);
  },
});
