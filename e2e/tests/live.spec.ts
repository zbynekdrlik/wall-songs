import { expect, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";

const SONG = `number = 900
title = "Koleda"
bpm = 90
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
`;

/** A low LED wall. */
const THEME = `name = "Vianoce"
[style]
font = "Anton"
weight = 400
size = 1.0
capitals = false
colour = "#ffffff"
glow = "#ff9a2e"
[wall]
width = 2560
height = 380
`;

const canvas = (page: Page) => page.getByTestId("hall").locator("canvas");

/** Width and height of the picture, and the part of its points that are light. */
const picture = (page: Page) =>
  canvas(page).evaluate((picture: HTMLCanvasElement) => {
    // The one on the page is drawn by the graphics card, and reading it slows it down.
    const copy = document.createElement("canvas");
    [copy.width, copy.height] = [picture.width, picture.height];
    const context = copy.getContext("2d", { willReadFrequently: true })!;
    context.drawImage(picture, 0, 0);
    const { data } = context.getImageData(0, 0, copy.width, copy.height);
    let light = 0;
    for (let i = 0; i < data.length; i += 4) light += data[i] > 150 ? 1 : 0;
    return { size: [copy.width, copy.height], light: light / (data.length / 4) };
  });

test("the operator sees what goes to the wall, as the wall cuts it", async ({ page, idle }) => {
  const heard = complaints(page);
  idle.write("songs/900.toml", SONG);
  idle.write("decks.toml", "6 = 900\n");
  idle.write("themes/event.toml", THEME);
  idle.replay("0 deck 6\n");
  await drawing(idle);
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto(`${idle.url}/live`);
  const hall = page.getByTestId("hall");
  await expect(hall).toContainText("Toto posiela wall-songs na stenu.");
  await expect(canvas(page)).not.toHaveClass(/old/);
  expect(await picture(page)).toEqual({ size: [640, 95], light: 0 });
  // The room for it was there before, so nothing moves under a finger.
  const shape = async () => {
    const box = (await canvas(page).boundingBox())!;
    return box.width / box.height;
  };
  expect(await shape()).toBeCloseTo(2560 / 380, 0);
  // On a wide screen as well: a dark strip beside the picture would look like one of the wall.
  await page.setViewportSize({ width: 1400, height: 1000 });
  await expect.poll(shape).toBeCloseTo(2560 / 380, 0);
  await page.setViewportSize({ width: 390, height: 800 });

  const light = async () => (await picture(page)).light;
  await page.getByTestId("lines").getByRole("button").first().click();
  await expect.poll(light).toBeGreaterThan(0.02);
  await page.getByTestId("black").click();
  await expect.poll(light).toBe(0);

  // Without wall-songs there is nothing to see.
  await idle.stop();
  await expect(hall).toHaveCount(0);
  // Only the service that is gone is missed.
  expect(heard.filter((one) => !/ERR_|WebSocket/.test(one))).toEqual([]);
});

/** What the player of the page says. */
const player = (page: Page) =>
  page.evaluate(() => {
    const now = (window as unknown as { __listen: () => { played: number; error: string | null } | null }).__listen();
    return now && { played: now.played, error: now.error };
  });

test("the operator hears the hall after a tap, and only then somebody sends it", async ({
  page,
  service,
}) => {
  const heard = complaints(page);
  let connected = false;
  const hall = service.hall(() => connected);
  await page.goto(`${service.url}/live`);
  const key = page.getByTestId("listen");
  await expect(key).toHaveAttribute("aria-pressed", "false");
  expect([await player(page), hall.isAsked()]).toEqual([null, false]);

  // Why there is nothing to hear is said.
  await key.click();
  await expect(key).toHaveAttribute("aria-pressed", "true");
  const said = page.getByTestId("hall");
  await expect(said).toContainText("Zvuk teraz nejde: v Dante Controlleri mu nikto neposiela zvuk sály.");
  connected = true;
  await expect(said).toContainText("Hrá zvuk zo sály.");
  await expect.poll(async () => (await player(page))?.played).toBeGreaterThan(50);
  expect((await player(page))?.error).toBeNull();
  expect(hall.isAsked()).toBe(true);

  // Another tap, and it ends everywhere.
  await key.click();
  await expect(key).toHaveAttribute("aria-pressed", "false");
  await expect(said).not.toContainText("Hrá zvuk");
  expect(await player(page)).toBeNull();
  await expect.poll(() => hall.isAsked(), { timeout: 10_000 }).toBe(false);
  hall.stop();
  expect(heard).toEqual([]);
});
