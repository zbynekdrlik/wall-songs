import { expect } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { Service } from "./service";

/** As dcontroller does it. */
async function put(service: Service, path: string, body: object, tag?: string) {
  const headers: Record<string, string> = { "content-type": "application/json" };
  if (tag) headers["if-match"] = tag;
  const init = { method: "PUT", headers, body: JSON.stringify(body) };
  return await fetch(service.url + path, init);
}

test("somebody at the wall turns it on again", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  const state = page.getByTestId("state");
  await expect(state).toContainText("Obraz sa kreslí");
  await expect(page.getByTestId("on")).toHaveCount(0);

  const off = await put(service, "/api/state", { state: "off" });
  expect(off.status).toBe(202);
  expect(await off.json()).toMatchObject({ state: "off", health: "ok", problems: [] });
  await expect(state).toHaveText("VypnutéZapnúť");
  await expect(state).toHaveClass("state off");
  await expect(page.getByTestId("rows").locator("div")).toHaveCount(0);
  await expect(page.getByTestId("event")).toHaveCount(0);

  // It stays off when the program starts again, and the open page knows.
  await service.stop();
  await expect(state).toHaveText("Služba neodpovedá");
  service.start();
  await expect(state).toHaveText("VypnutéZapnúť");
  expect((await service.status()).engine.pictures).toBe(0);

  await page.getByTestId("on").click();
  await expect(state).toContainText("Obraz sa kreslí, ale nevysiela");
  await drawing(service);
  expect((await service.status()).state).toBe("on");
  await expect(page.getByTestId("on")).toHaveCount(0);

  const refused = /^error: WebSocket connection to .* failed: .*ERR_CONNECTION_REFUSED/;
  expect(heard.filter((line) => !refused.test(line))).toEqual([]);
});

test("the page says why it cannot be turned on", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  const good = service.read("config.toml");
  await put(service, "/api/state", { state: "off" });
  service.write("config.toml", "fps = 0");
  await page.getByTestId("on").click();
  const state = page.getByTestId("state");
  await expect(state).toContainText("Nedá sa zapnúť: ");
  await expect(state).toContainText("fps = 0 is not between 1 and 240");

  service.write("config.toml", good);
  await page.getByTestId("on").click();
  await expect(state).toContainText("Obraz sa kreslí");
  await expect(state).not.toContainText("Nedá sa");
  // Chrome writes a line for the refusal, and `complaints` one as well.
  expect(heard.sort()).toEqual([
    `400 ${service.url}/api/state`,
    "error: Failed to load resource: the server responded with a status of 400 (Bad Request)",
  ]);
});

test("while it is off, the page of the operator has nothing to tap", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(`${service.url}/live`);
  await expect(page.getByTestId("black")).toBeVisible();
  await put(service, "/api/state", { state: "off" });
  await expect(page.getByTestId("trouble")).toHaveText("Vypnuté");
  await expect(page.getByRole("button")).toHaveCount(0);
  await expect(page.getByTestId("song")).toHaveText("Zatiaľ nehrá žiadna skladba");
  await put(service, "/api/state", { state: "on" });
  await expect(page.getByTestId("black")).toBeVisible();
  await expect(page.getByTestId("types").locator(".tiles button")).toHaveCount(6);
  expect(heard).toEqual([]);
});

test("while it is off, the pages for preparation say so and turn it on", async ({
  page,
  idle,
  site,
}) => {
  const heard = complaints(page);
  site.setlist = ["MODE GO LIVE 1 !!!", "900 Koleda {A 120 4/4}", "MODE REC STOP"];
  const song = 'number = 900\ntitle = "Koleda"\nbpm = 120\n[[main]]\nnumber = 1\ntext = "Radujme sa!"\n';
  idle.write("songs/900.toml", song);
  idle.write("decks.toml", "6 = 900\n");
  idle.start();
  await drawing(idle);
  await put(idle, "/api/state", { state: "off" });

  await page.goto(`${idle.url}/prepare`);
  await expect(page.getByTestId("off")).toContainText("Vypnuté");
  await expect(page.getByRole("link", { name: /900 ?Koleda/ })).toBeVisible();
  // Neither the setlist nor the songs are what is wrong.
  await expect(page.locator("main")).not.toContainText("chýba");
  await expect(page.locator("main")).not.toContainText("Nemá");
  await page.getByTestId("off").getByRole("button", { name: "Zapnúť" }).click();
  const event = page.getByTestId("event").locator("li");
  await expect(event).toHaveText([/Pripravená/]);
  await expect(page.getByTestId("off")).toHaveCount(0);

  await put(idle, "/api/state", { state: "off" });
  await event.getByRole("link").click();
  await page.getByTestId("trouble").getByRole("button", { name: "Zapnúť" }).click();
  await expect(page.getByTestId("film-state")).toHaveText("Bubon v ukážke je vymyslený.");
  await expect(page.getByTestId("trouble")).toHaveCount(0);
  // Chrome writes a line for the film that is refused while it is off, and `complaints` one too.
  expect(heard.filter((line) => !/503|Service Unavailable/.test(line))).toEqual([]);
});

test("another size of the picture is taken over and seen on the page", async ({ page, service }) => {
  const heard = complaints(page);
  await page.goto(service.url);
  await expect(page.getByTestId("rows")).toContainText("640 × 360, 30 za sekundu");
  const read = await fetch(`${service.url}/api/config`);
  const config = await read.json();
  const tag = read.headers.get("etag")!;
  const smaller = { ...config, width: 320, height: 180 };
  const done = await put(service, "/api/config", smaller, tag);
  expect(done.status).toBe(200);
  expect(await done.json()).toEqual(smaller);
  await expect(page.getByTestId("rows")).toContainText("320 × 180, 30 za sekundu");
  expect(service.read("config.toml")).toContain("width = 320\nheight = 180\n");
  expect((await put(service, "/api/config", config, tag)).status).toBe(412);
  expect(heard).toEqual([]);
});
