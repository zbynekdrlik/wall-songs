import { spawnSync } from "child_process";
import { createServer } from "http";
import { AddressInfo } from "net";
import { expect, Page } from "@playwright/test";
import { complaints, drawing, test } from "./fixtures";
import { PROGRAM, Service } from "./service";

const SONG = `number = 900
title = "Koleda"
bpm = 120
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
beats = 4
motion = ["land", "leave"]
[[main]]
number = 2
text = "Radujme sa!"
beats = 4
motion = ["rise"]
`;

const motion = (...names: string[]) =>
  names.map((use) => ({ use, strength: 1, speed: 1, delay: 0 }));

const DRAFTS = [
  {
    name: "Tiché svetlo",
    why: "Slová sa pomaly rozsvietia.",
    groups: [{ phrases: ["main 1"], motion: motion("focus", "leave") }],
  },
  {
    name: "Mäkký nádych",
    why: "Text sa jemne usadí a dýcha.",
    groups: [{ phrases: ["main 1", "main 2"], motion: motion("settle", "breathe") }],
  },
];

/** An AI that always answers the same, in the way of OpenRouter. */
class Ai {
  status = 200;
  /** What it answers with. */
  drafts: object[] = DRAFTS;
  /** What it was asked. */
  readonly seen: { authorization?: string; body: any }[] = [];
  /** The answer waits for this. */
  ready: Promise<void> = Promise.resolve();
  private readonly server = createServer(async (question, answer) => {
    let text = "";
    for await (const part of question) text += part;
    const { authorization } = question.headers;
    this.seen.push({ authorization, body: JSON.parse(text) });
    await this.ready;
    const [first, second] = this.drafts;
    const content = JSON.stringify({ first, second });
    answer.writeHead(this.status, { "content-type": "application/json" });
    answer.end(JSON.stringify({ choices: [{ message: { content } }] }));
  });

  async start(service: Service) {
    await new Promise<void>((done) => this.server.listen(0, "127.0.0.1", done));
    const { port } = this.server.address() as AddressInfo;
    service.configure(`[ai]\naddress = "http://127.0.0.1:${port}"\n`);
  }

  async stop() {
    this.server.closeAllConnections();
    await new Promise((done) => this.server.close(done));
  }
}

const KEY = "k".repeat(24);

/** As a person does it on the PC. */
function giveKey(service: Service) {
  const given = spawnSync(PROGRAM, ["ai-key", "--root", service.root], { input: `${KEY}\n` });
  expect(given.stdout.toString()).toBe("the key is kept\n");
}

const phrase = (page: Page, text: string) =>
  page.getByTestId("phrases").getByRole("button", { name: text });
const card = (page: Page, name: string) =>
  page.getByTestId("ideas").getByRole("button", { name });

test("a feeling is said, a draft is chosen by looking and saved", async ({ idle, page }) => {
  const ai = new Ai();
  await ai.start(idle);
  giveKey(idle);
  idle.write("songs/900.toml", SONG);
  idle.start();
  await drawing(idle);
  const wrong = complaints(page);
  await page.goto(`${idle.url}/prepare/900`);
  await expect(page.getByTestId("film-state")).toHaveText("Bubon v ukážke je vymyslený.");
  await expect(phrase(page, "Narodil sa")).toContainText("Dopad");

  // One tap is a whole wish. The page can be used while the AI thinks.
  let answer = () => {};
  ai.ready = new Promise((done) => (answer = done));
  const wish = page.getByTestId("wish");
  await wish.getByRole("button", { name: "Pokojnejšie" }).click();
  await expect(page.getByTestId("wish-state")).toHaveText("AI pripravuje tri návrhy…");
  await expect(wish.getByRole("button", { name: "Navrhnúť" })).toBeDisabled();
  await page.getByTestId("play").click();
  answer();
  await expect(card(page, "Tiché svetlo")).toContainText("Slová sa pomaly rozsvietia.");
  expect(ai.seen.length).toBe(1);
  expect(ai.seen[0].authorization).toBe(`Bearer ${KEY}`);
  const asked = ai.seen[0].body.messages[1].content;
  expect(asked).toContain("The wish is about main 1. ");

  // Taken, but not saved; another draft leaves nothing of the first one.
  await card(page, "Tiché svetlo").click();
  await expect(card(page, "Tiché svetlo")).toHaveAttribute("aria-pressed", "true");
  await expect(phrase(page, "Narodil sa")).toContainText("Zaostrenie");
  await expect(page.getByTestId("saved")).toHaveText("Máš neuložené zmeny.");
  await expect(page.getByTestId("film-state")).toHaveText("Bubon v ukážke je vymyslený.");
  await card(page, "Mäkký nádych").click();
  await expect(phrase(page, "Narodil sa")).not.toContainText("Zaostrenie");
  // The wish was about this phrase only, whatever the AI has written.
  await expect(phrase(page, "Radujme sa!")).toContainText("Zdola");
  await card(page, "Pôvodné").click();
  await expect(phrase(page, "Narodil sa")).toContainText("Dopad");
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).toBe(SONG);

  // An AI that is silent takes nothing away.
  await card(page, "Tiché svetlo").click();
  ai.status = 429;
  await wish.getByRole("button", { name: "Silnejšie" }).click();
  const busy = "AI má práve veľa otázok. Skús to o chvíľu.";
  await expect(page.getByTestId("wish-state")).toHaveText(busy);
  await expect(card(page, "Tiché svetlo")).toHaveAttribute("aria-pressed", "true");
  await card(page, "Pôvodné").click();
  await expect(phrase(page, "Narodil sa")).toContainText("Dopad");
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  ai.status = 200;

  // The drafts of a phrase go with it. For the whole song in words of one's own.
  await phrase(page, "Radujme sa!").click();
  await expect(page.getByTestId("ideas")).toHaveCount(0);
  await wish.getByRole("button", { name: "celá skladba" }).click();
  await wish.getByRole("textbox").fill("ako tichá modlitba");
  await wish.getByRole("textbox").press("Enter");
  await expect(card(page, "Mäkký nádych")).toContainText("Mení 2 frázy.");
  expect(ai.seen[2].body.messages[1].content).toContain('the whole song. The wish: "ako tichá');
  // The first draft does not change this phrase: the page goes to the one that it changes.
  await card(page, "Tiché svetlo").click();
  await expect(phrase(page, "Narodil sa")).toHaveAttribute("aria-pressed", "true");
  await card(page, "Mäkký nádych").click();
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  await expect(page.getByTestId("ideas")).toHaveCount(0);
  const saved = idle.read("songs/900.toml");
  expect(saved.match(/motion = \["settle", "breathe"\]/g)).toHaveLength(2);
  // The browser tells about the silence, too, and about nothing else.
  expect(wrong.filter((one) => !one.includes("424"))).toEqual([]);
  await ai.stop();
});

test("the letters and a background get drafts in the same way", async ({ idle, page }) => {
  const ai = new Ai();
  await ai.start(idle);
  giveKey(idle);
  idle.write("songs/900.toml", SONG);
  idle.start();
  await drawing(idle);
  const wrong = complaints(page);
  await page.goto(`${idle.url}/prepare/900`);
  const wish = page.getByTestId("wish");
  const side = (name: string) => page.getByTestId("halves").getByRole("button", { name });
  const saved = page.getByTestId("saved");

  // The look is that of the whole song, so there is nothing to choose.
  const look = (glow: string, accent: string, size: number) => ({
    font: "Anton 400",
    size,
    capitals: true,
    colour: "#fff4dc",
    glow,
    accent,
    outline: "#ffffff",
    shadow: 0.6,
    shadow_colour: "#000000",
  });
  ai.drafts = [
    { name: "Nočná modrá", why: "Text svieti ako obloha.", ...look("#2040ff", "#80ffff", 1) },
    { name: "Ohnivá", why: "Text horí.", ...look("#ff2000", "#ffff00", 1.2) },
  ];
  await side("Vzhľad").click();
  await expect(wish.getByRole("button", { name: "celá skladba" })).toHaveCount(0);
  await wish.getByRole("button", { name: "Pokojnejšie" }).click();
  await expect(card(page, "Nočná modrá")).toContainText("Anton");
  expect(ai.seen[0].body.messages[1].content).toContain("The wish is about the look");
  const glow = page.getByTestId("glow").locator("input");
  await card(page, "Ohnivá").click();
  await expect(glow).toHaveValue("#ff2000");
  await card(page, "Nočná modrá").click();
  await expect(glow).toHaveValue("#2040ff");
  await expect(saved).toHaveText("Máš neuložené zmeny.");

  // The song has no background: the wish is about a new one, in the colours that are on the page.
  const light = (light: string, over = "add", strength = 1) => ({ light, over, strength });
  ai.drafts = [
    { name: "Závesy svetla", why: "Pomaly sa vlnia.", lights: [light("aurora")] },
    {
      name: "Hviezdna látka",
      why: "Vlny a nad nimi body.",
      lights: [light("waves", "add", 0.8), light("stars", "screen", 0.4)],
    },
  ];
  await side("Pozadia").click();
  await expect(page.getByTestId("ideas")).toHaveCount(0);
  await wish.getByRole("textbox").fill("pokojná noc");
  await wish.getByRole("textbox").press("Enter");
  await expect(card(page, "Hviezdna látka")).toContainText("Hodváb + Hviezdny prach");
  await expect(card(page, "Hviezdna látka").locator("img")).toHaveCount(2);
  const asked = ai.seen[1].body.messages[1].content;
  expect(asked).toContain("the light around them is #2040ff");
  expect(asked).toContain('about a new background. The wish: "pokojná noc"');
  const lines = page.getByTestId("backgrounds").getByRole("button");
  await card(page, "Závesy svetla").click();
  await expect(lines).toHaveCount(1);
  await expect(page.getByTestId("layers").getByRole("listitem")).toHaveCount(1);
  await expect(page.getByTestId("film-state")).toHaveText("Prvé sekundy pozadia.");
  await card(page, "Pôvodné").click();
  await expect(lines).toHaveCount(0);
  await card(page, "Hviezdna látka").click();
  await expect(page.getByTestId("layers").getByRole("listitem")).toHaveCount(2);

  // Another one for the background that is there, or one more.
  await wish.getByRole("button", { name: "nové pozadie" }).click();
  await wish.getByRole("button", { name: "Navrhnúť" }).click();
  await card(page, "Závesy svetla").click();
  await expect(lines).toHaveCount(2);
  await card(page, "Pôvodné").click();
  await expect(lines).toHaveCount(1);
  await wish.getByRole("button", { name: "toto pozadie" }).click();
  await wish.getByRole("button", { name: "Navrhnúť" }).click();
  await expect.poll(() => ai.seen.length).toBe(4);
  expect(ai.seen[3].body.messages[1].content).toContain("about the background 1.");
  // Whoever wants to choose alone gets the gallery in its place.
  await page.getByTestId("another-loop").first().click();
  await expect(wish).toHaveCount(0);
  await page.getByTestId("close-gallery").click();
  await expect(wish).toBeVisible();

  expect(idle.read("songs/900.toml")).toBe(SONG);
  await page.getByTestId("save").click();
  await expect(saved).toHaveText("Všetko je uložené.");
  const text = idle.read("songs/900.toml");
  expect(text).toContain('glow = "#2040ff"');
  expect(text).toMatch(/live = "waves", strength = 0\.8/);
  expect(text).toMatch(/live = "stars", over = "screen", strength = 0\.4/);
  expect(wrong).toEqual([]);
  await ai.stop();
});

test("the AI drafts how the backgrounds go with the whole song", async ({ idle, page, site }) => {
  const ai = new Ai();
  await ai.start(idle);
  giveKey(idle);
  const behind = '[[background]]\nnumber = 1\nloops = [{ live = "rays", strength = 0.7 }]\n';
  idle.write("songs/900.toml", SONG + behind);
  const name = "900 Koleda {A 120 4/4}";
  site.setlist = ["MODE GO LIVE 1 !!!", name, "MODE REC STOP"];
  site.passages = { [name]: [["Sloha", 0], ["Refrén", 16], ["Záver", 40]] };
  idle.start();
  await drawing(idle);
  const wrong = complaints(page);
  await page.goto(`${idle.url}/prepare/900`);
  await page.getByTestId("halves").getByRole("button", { name: "Priebeh" }).click();

  // One draft is enough, and one tap asks for it.
  const look = (bright: number, over: object[] = [], ...motion: string[]) => ({
    bright,
    jump: 0,
    over,
    motion: motion.map((use) => ({ use, strength: 1, speed: 1, delay: 0 })),
  });
  const stars = { light: "stars", over: "screen", strength: 0.3 };
  ai.drafts = [
    {
      name: "Od ticha k radosti",
      why: "Sloha je pokojná, refrén sa rozžiari.",
      passages: { p01: "quiet", p02: "strong", p03: "quiet" },
      looks: {
        quiet: look(0.4),
        middle: look(0.6),
        strong: look(0.9, [stars], "slam", "leave"),
        strongest: look(1),
      },
    },
  ];
  let answer = () => {};
  ai.ready = new Promise((done) => (answer = done));
  const wish = page.getByTestId("wish");
  await wish.getByRole("button", { name: "Podľa nahrávky" }).click();
  await expect(page.getByTestId("wish-state")).toHaveText("AI pripravuje návrh…");
  answer();
  const draft = card(page, "Od ticha k radosti");
  await expect(draft).toContainText("Pozadie sa v skladbe zmení 2-krát.");
  await expect(draft).toContainText("V jednej časti prídu texty inak.");
  expect(ai.seen.length).toBe(1);
  expect(ai.seen[0].body.messages[1].content).toContain('- p02 "Refrén", 24 beats');

  // It is seen in the course at once, and the way back leads to what was there.
  const steps = page.getByTestId("steps-behind").getByRole("button");
  await expect(steps).toHaveCount(0);
  await draft.click();
  await expect(steps).toHaveCount(3);
  const told = () => steps.evaluateAll((all) => all.map((one) => one.getAttribute("aria-label")));
  const course = ["pozadie 1 od 0:00,0", "pozadie 2 od 0:08,0", "pozadie 1 od 0:20,0"];
  expect(await told()).toEqual(course);
  // The texts of the chorus come with more force. A tap goes there.
  const moving = page.getByTestId("moving").getByRole("listitem");
  await expect(moving).toHaveCount(1);
  await expect(moving).toContainText("Refrén, 0:07,0 až 0:19,0: Úder + ");
  await moving.getByRole("button", { name: "Ísť tam" }).click();
  await expect(page.getByTestId("line-time")).toHaveText("0:07,0");
  await card(page, "Pôvodné").click();
  await expect(steps).toHaveCount(0);
  await expect(moving).toHaveCount(0);
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  await draft.click();
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  const saved = idle.read("songs/900.toml");
  expect(saved).toMatch(/background = \[\s*\[0, 1\], \[16, 2\], \[40, 1\],?\s*\]/);
  expect(saved).toMatch(/live = "stars", over = "screen", strength = 0\.3/);
  expect(saved).toContain('[[part]]\nfrom = 14\nto = 38\nmotion = ["slam", "leave"]\n');
  // One that does not fit goes, and the texts move there as they say themselves.
  await moving.getByRole("button", { name: "Nechať podľa fráz" }).click();
  await expect(moving).toHaveCount(0);
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  expect(idle.read("songs/900.toml")).not.toContain("[[part]]");
  expect(wrong).toEqual([]);
  await ai.stop();
});

test("without a key there is no AI on the page, and a silence is explained", async ({
  idle,
  page,
}) => {
  const ai = new Ai();
  await ai.start(idle);
  idle.write("songs/900.toml", SONG);
  idle.start();
  await drawing(idle);
  const wrong = complaints(page);
  await page.goto(`${idle.url}/prepare/900`);
  await expect(page.getByTestId("text")).toHaveValue("Narodil sa Kristus Pán");
  await expect(page.getByTestId("wish")).toHaveCount(0);
  expect(wrong).toEqual([]);

  // The key counts at once, without a start.
  giveKey(idle);
  await page.reload();
  ai.status = 402;
  await page.getByTestId("wish").getByRole("button", { name: "Tvrdšie" }).click();
  const why = "Na účte u poskytovateľa AI sa minul kredit.";
  await expect(page.getByTestId("wish-state")).toHaveText(why);
  await expect(page.getByTestId("trouble")).toHaveCount(0);
  // The browser tells about the refusal, too, and about nothing else.
  expect(wrong.filter((one) => !one.includes("424"))).toEqual([]);
  await ai.stop();
});
