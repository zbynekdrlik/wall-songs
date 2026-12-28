import { expect, Locator, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";

/** The window on the PC of the songs: maximised on 2560 x 1440 at 125 %. */
const WINDOW = { width: 2048, height: 1085 };
/** As much is free at the edges of a page at most. */
const EDGE = 40;

const SONG = `number = 900
title = "Koleda"
bpm = 90
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
[[main]]
number = 2
text = "Radujme sa!"
`;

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

type Box = { x: number; y: number; width: number; height: number };

const box = async (of: Locator) => (await of.boundingBox())!;

/** They stand from the left edge of the window to the right one, in this order, none over another. */
function side_by_side(boxes: Box[]) {
  expect(boxes[0].x).toBeLessThan(EDGE);
  for (const [i, next] of boxes.slice(1).entries()) {
    const before = boxes[i];
    const gap = next.x - (before.x + before.width);
    expect(gap, `between ${i} and ${i + 1}`).toBeGreaterThanOrEqual(0);
    expect(gap, `between ${i} and ${i + 1}`).toBeLessThan(EDGE);
    expect(Math.abs(next.y - boxes[0].y), `the top of ${i + 1}`).toBeLessThan(EDGE);
  }
  const last = boxes.at(-1)!;
  expect(last.x + last.width).toBeGreaterThan(WINDOW.width - EDGE);
  expect(last.x + last.width).toBeLessThanOrEqual(WINDOW.width);
}

/** How far the page goes over the window, to the right and down. */
const over = (page: Page) =>
  page.evaluate(() => {
    const { scrollWidth, scrollHeight } = document.documentElement;
    return [scrollWidth - innerWidth, scrollHeight - innerHeight];
  });

test("a window on a PC is used from edge to edge", async ({ page, site, idle }) => {
  const heard = complaints(page);
  const songs = ["900 Koleda {A 90 4/4}", "901 Radosť {A 100 4/4}"];
  site.setlist = ["MODE GO LIVE 1 !!!", ...songs, "MODE REC STOP"];
  idle.write("songs/900.toml", SONG);
  idle.write("decks.toml", "6 = 900\n");
  idle.write("themes/event.toml", THEME);
  idle.configure("[wall]\n");
  idle.replay("0 deck 6\n");
  await drawing(idle);
  await page.setViewportSize(WINDOW);

  // The operator has all of it in sight, and the page stands still.
  await page.goto(`${idle.url}/live`);
  const [lines, types] = [page.getByTestId("lines"), page.getByTestId("types")];
  await expect(lines.getByRole("button")).toHaveCount(2);
  // The switches stand over the lines.
  const leading = lines.locator("..");
  side_by_side([await box(leading), await box(types), await box(page.getByTestId("wall"))]);
  const hall = await box(page.getByTestId("hall"));
  expect(hall.width).toBeGreaterThan(WINDOW.width - 2 * EDGE);
  expect(hall.y + hall.height).toBeLessThanOrEqual((await box(leading)).y);
  const list = await box(lines);
  expect(list.y + list.height).toBeGreaterThan(WINDOW.height - EDGE);
  expect(await over(page)).toEqual([0, 0]);

  // How it is, the songs of the event, and the numbers.
  await page.goto(idle.url);
  const event = page.getByTestId("event");
  await expect(event).toContainText("Koleda");
  const rows = page.getByTestId("rows");
  await expect(rows.locator("div").first()).toBeVisible();
  const state = await box(page.getByTestId("state"));
  side_by_side([state, await box(event), await box(rows)]);
  const wall = await box(page.getByTestId("wall"));
  expect(wall.y).toBeGreaterThanOrEqual(state.y + state.height);
  expect(wall.width).toBeCloseTo(state.width, 0);
  expect(await over(page)).toEqual([0, 0]);

  // The songs stand beside each other.
  await page.goto(`${idle.url}/prepare`);
  const cards = page.locator(".songs").first().locator("li");
  await expect(cards).toHaveCount(2);
  const [first, second] = [await box(cards.nth(0)), await box(cards.nth(1))];
  expect([second.y, second.x > first.x]).toEqual([first.y, true]);
  expect((await over(page))[0]).toBe(0);

  // One song: its phrases, a large film, and what can be said about it.
  await page.goto(`${idle.url}/prepare/900`);
  const film = page.getByTestId("film");
  await expect(film).toBeVisible();
  side_by_side([await box(page.locator(".phrases")), await box(page.locator(".work"))]);
  // Until it is drawn, there is a dark one of another shape.
  await expect.poll(async () => (await box(film)).width).toBeGreaterThan(800);
  for (const side of ["Vzhľad", "Pozadia", "Priebeh"]) {
    await page.getByTestId("halves").getByRole("button", { name: side }).click();
    const desk = page.locator(".desk");
    await expect(desk).toBeVisible();
    side_by_side([await box(desk)]);
    expect((await over(page))[0], side).toBe(0);
  }
  expect(heard).toEqual([]);
});
