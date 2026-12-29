import { expect } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { Desk } from "./service";

const background = (number: number, scene: string) =>
  `[[background]]\nnumber = ${number}\nlights = "${scene}"\nloops = [{ live = "waves" }]\n`;

const SONG = `number = 900
title = "Koleda"
bpm = 120
[[main]]
number = 1
text = "Radujme sa!"
# Calm, for the verses.
[[background]]
number = 1
loops = [{ live = "waves" }]   # from the sea
${background(2, "scene-01")}
[course]
main = [[0, 1]]
background = [[0, 1], [64, 2], [128, 0]]
`;

test("a scene is chosen for a background, and the lights go over to it with the song", async ({
  page,
  idle,
  site,
}) => {
  const heard = complaints(page);
  const desk = new Desk();
  try {
    site.setlist = ["MODE GO LIVE 1 !!!", "900 Koleda {A 120 4/4}", "MODE REC STOP"];
    idle.configure(`[lights]\nurl = "${await desk.start()}"\n`);
    // The scenes go with the backgrounds, so there has to be a stream of these.
    idle.write("loops/Snow - Slow.txt", "");
    const folder = JSON.stringify(`${idle.root}/loops`);
    idle.configure(`[backgrounds]\nname = "BG"\nfolders = [${folder}]\n`);
    idle.write("songs/900.toml", SONG);
    idle.write("decks.toml", "6 = 900\n");
    idle.start();
    await drawing(idle);

    // In the preparation: every background names its scene.
    await page.goto(`${idle.url}/prepare/900`);
    await page.getByTestId("halves").getByRole("button", { name: "Pozadia" }).click();
    const scenes = page.getByTestId("hall-lights").getByRole("button");
    await expect(scenes).toHaveText(["Modrá", "Jantárová", "Nemeniť"]);
    const pressed = (name: string) =>
      expect(scenes.filter({ hasText: name })).toHaveAttribute("aria-pressed", "true");
    await pressed("Nemeniť");
    await scenes.filter({ hasText: "Jantárová" }).click();
    await pressed("Jantárová");
    await expect(page.getByTestId("saved")).toHaveText("Máš neuložené zmeny.");
    await page.getByTestId("backgrounds").getByRole("button").nth(1).click();
    await pressed("Modrá");
    await page.getByTestId("save").click();
    await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
    const file = idle.read("songs/900.toml");
    expect(file).toContain('loops = [{ live = "waves" }]   # from the sea\nlights = "scene-06"');
    expect(file).toContain("# Calm, for the verses.");
    expect(desk.begun).toEqual([]);

    // The song begins, and its lights with it: within a third of a second, as its picture.
    await page.goto(`${idle.url}/live`);
    const lights = page.getByTestId("lights");
    await expect(lights).toContainText("Nesvieti žiadna farebná scéna.");
    site.play(1, 0);
    await expect(lights).toContainText("Svieti Jantárová, spustila ju skladba.");
    expect(desk.begun).toEqual([{ id: "scene-06", fade_s: expect.closeTo(1 / 3, 2) }]);

    // They have its tempo as well, and where a bar begins. What somebody taps after that stays.
    await expect(lights).toContainText("Tempo 120 majú zo skladby.");
    expect(desk.tempos.length).toBe(1);
    expect(desk.tempos[0].bpm).toBe(120);
    expect(desk.tempos[0].beat_in_s).toBeLessThan(2);
    desk.tap(100);
    await expect(lights).toContainText("Tempo 100 im dal osvetľovač.");
    await page.waitForTimeout(1_500);
    expect(desk.tempos.length).toBe(1);

    // Another background of the song has another scene, and comes slowly.
    site.play(1, 62);
    await expect(lights).toContainText("Svieti Modrá, spustila ju skladba.");
    expect(desk.begun.length).toBe(2);
    expect(desk.begun[1].fade_s).toBeGreaterThan(0.5);

    // The hand at the lights counts, also when the song is over.
    desk.choose("scene-06");
    await expect(lights).toContainText("Svieti Jantárová, skladba ju nespustila.");
    site.play(1, 128);
    await page.waitForTimeout(1_000);
    expect(desk.begun.length).toBe(2);

    // One tap keeps the songs away from the lights, also after a restart.
    const button = lights.getByRole("button");
    await expect(button).toHaveAttribute("aria-pressed", "true");
    await button.click();
    await expect(button).toHaveAttribute("aria-pressed", "false");
    site.play(1, 64);
    await page.waitForTimeout(1_000);
    expect(desk.begun.length).toBe(2);
    expect(JSON.parse(idle.read("lights.json"))).toEqual({ on: false });
    expect(heard).toEqual([]);
  } finally {
    await desk.stop();
  }
});
