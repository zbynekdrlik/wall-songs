import { expect, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { Service } from "./service";

const SONG = `# The song of the shepherds.
number = 900
title = "Koleda"
bpm = 120

[[main]]
number = 1
text = "Radujme sa!"
motion = []

# Calm, for the verses.
[[background]]
number = 1
loops = [{ file = "Snow - Slow.png" }]   # from the winter set
`;

/** A photo of one colour, as a file. A background can be a photo as well as a loop. */
async function photo(page: Page, colour: string): Promise<Buffer> {
  const url = await page.evaluate((colour) => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 320, height: 180 });
    const context = canvas.getContext("2d")!;
    context.fillStyle = colour;
    context.fillRect(0, 0, 320, 180);
    return canvas.toDataURL("image/png");
  }, colour);
  return Buffer.from(url.split(",")[1], "base64");
}

async function start(page: Page, service: Service) {
  service.write("songs/900.toml", SONG);
  service.write("decks.toml", "6 = 900\n");
  service.write("loops/Snow - Slow.png", await photo(page, "#000050"));
  service.write("loops/winter/Fire - Fast.png", await photo(page, "#c00000"));
  service.write("loops/winter/Dust - Subtle.png", await photo(page, "#006000"));
  const folder = JSON.stringify(`${service.root}/loops`);
  service.configure(`[backgrounds]\nname = "BG"\nfolders = [${folder}]\n`);
  service.start();
  await drawing(service);
}

/** Red, green and blue in the upper left corner of the film, where no text stands. */
const corner = (page: Page) =>
  page.getByTestId("film").evaluate((film: HTMLCanvasElement) => {
    // From a copy: the browser complains about a canvas that is read again and again.
    const copy = Object.assign(document.createElement("canvas"), { width: 1, height: 1 });
    const context = copy.getContext("2d")!;
    context.drawImage(film, 5, 5, 1, 1, 0, 0, 1, 1);
    const at = context.getImageData(0, 0, 1, 1).data;
    return [at[0], at[1], at[2]];
  });

/** Waits until the corner of the film has nearly this colour. */
async function shows(page: Page, colour: number[]) {
  await expect(async () => {
    const seen = await corner(page);
    const off = seen.map((value, i) => Math.abs(value - colour[i]));
    expect(Math.max(...off), `${seen} is not ${colour}`).toBeLessThan(14);
  }).toPass();
}

const side = (page: Page, name: string) =>
  page.getByTestId("halves").getByRole("button", { name });
const tiles = (page: Page) => page.getByTestId("gallery").locator("[data-loop]");
const tile = (page: Page, name: string) => page.locator(`[data-loop="${name}"]`);
const layers = (page: Page) => page.getByTestId("layers").locator("li");

test("a background is chosen by looking, seen behind the text and saved", async ({
  page,
  idle,
}) => {
  const heard = complaints(page);
  await start(page, idle);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`${idle.url}/prepare/900`);
  await expect(page.getByTestId("film-state")).toHaveText("Bubon v ukážke je vymyslený.");
  await shows(page, [0, 0, 0]);

  // The background of the song as it is.
  await side(page, "Pozadia").click();
  await expect(page.getByTestId("backgrounds").getByRole("button")).toHaveText(/^1Snow1 slučka/);
  await shows(page, [0, 0, 80]);
  await expect(page.getByTestId("film-state")).toHaveText("Prvé sekundy pozadia.");
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");

  // Another loop, found by its picture, its pace and its name.
  await layers(page).first().getByTestId("another-loop").click();
  await expect(tiles(page)).toHaveCount(3);
  await expect(page.getByTestId("found")).toHaveText("3 slučky z 3");
  const picture = tile(page, "Fire - Fast.png").locator("img");
  await expect(picture).toBeVisible();
  await expect
    .poll(() => picture.evaluate((image: HTMLImageElement) => image.naturalWidth))
    .toBe(320);
  await expect(tile(page, "Snow - Slow.png")).toHaveAttribute("aria-pressed", "true");
  await page.getByTestId("paces").getByRole("button", { name: "Rýchle" }).click();
  await expect(tiles(page)).toHaveCount(1);
  await expect(page.getByTestId("found")).toHaveText("1 slučka z 3");
  await tile(page, "Fire - Fast.png").click();
  await shows(page, [192, 0, 0]);
  await expect(page.getByTestId("saved")).toHaveText("Máš neuložené zmeny.");
  await page.getByTestId("paces").getByRole("button", { name: "Rýchle" }).click();
  await page.getByTestId("shades").getByRole("button", { name: "Zelené" }).click();
  await expect(tiles(page)).toHaveCount(1);
  await page.getByTestId("shades").getByRole("button", { name: "Zelené" }).click();

  // One more over it: half of its light.
  await page.getByTestId("loop-over").click();
  await page.getByTestId("search").fill("dust");
  await expect(tiles(page)).toHaveCount(1);
  await tile(page, "Dust - Subtle.png").click();
  await expect(layers(page)).toHaveCount(2);
  await shows(page, [192, 48, 0]);
  await layers(page).nth(1).getByTestId("light").fill("1");
  await expect(layers(page).nth(1)).toContainText("100 %");
  await shows(page, [192, 96, 0]);
  await page.getByTestId("close-gallery").click();
  await expect(page.getByTestId("gallery")).toHaveCount(0);

  // Behind the text.
  await side(page, "Texty").click();
  await shows(page, [0, 0, 0]);
  await page.getByTestId("behind").getByRole("button", { name: "1" }).click();
  await shows(page, [192, 96, 0]);

  // A second background of one loop.
  await side(page, "Pozadia").click();
  await page.getByTestId("new-background").click();
  await tile(page, "Snow - Slow.png").click();
  await expect(page.getByTestId("backgrounds").getByRole("button")).toHaveText([/^1Fire \+ Dust/, /^2Snow/]);
  await shows(page, [0, 0, 80]);

  expect(idle.read("songs/900.toml"), "it is not saved").toBe(SONG);
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const file = idle.read("songs/900.toml");
  // The remark stays, and the texts are as they were.
  expect(file).toContain('# Calm, for the verses.\n[[background]]\nnumber = 1\n');
  expect(file).toContain('{ file = "Fire - Fast.png" }');
  expect(file).toMatch(/\{ file = "Dust - Subtle.png", over = "screen"(, strength = 1(\.0)?)? \}/);
  expect(file).toMatch(/\[\[background\]\]\nnumber = 2\nloops = \[\s*\{ file = "Snow - Slow.png" \}/);
  expect(file.split("[[background]]")[0]).toBe(SONG.split("[[background]]")[0]);

  // Without its last loop a background is gone.
  await page.getByTestId("backgrounds").getByRole("button", { name: "Snow" }).click();
  await layers(page).getByTestId("loop-away").click();
  await expect(page.getByTestId("backgrounds").getByRole("button")).toHaveCount(1);
  await shows(page, [192, 96, 0]);
  expect(heard).toEqual([]);
});

test("a loop that is not there is told", async ({ page, idle }) => {
  const heard = complaints(page);
  await start(page, idle);
  idle.write("songs/900.toml", SONG.replace("Snow - Slow", "Lost - Slow"));
  await page.goto(`${idle.url}/prepare/900`);
  await side(page, "Pozadia").click();
  await expect(layers(page).first()).toContainText(
    "Tento súbor v priečinkoch nie je, na stene bude chýbať.",
  );
  await shows(page, [0, 0, 0]);
  expect(heard).toEqual([]);
});
