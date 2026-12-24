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
    const [first, second] = DRAFTS;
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

  // The drafts of a phrase go with it. For the whole song in words of one's own.
  await phrase(page, "Radujme sa!").click();
  await expect(page.getByTestId("ideas")).toHaveCount(0);
  await wish.getByRole("button", { name: "celá skladba" }).click();
  await wish.getByRole("textbox").fill("ako tichá modlitba");
  await wish.getByRole("textbox").press("Enter");
  await expect(card(page, "Mäkký nádych")).toContainText("Mení 2 frázy.");
  expect(ai.seen[1].body.messages[1].content).toContain('the whole song. The wish: "ako tichá');
  // The first draft does not change this phrase: the page goes to the one that it changes.
  await card(page, "Tiché svetlo").click();
  await expect(phrase(page, "Narodil sa")).toHaveAttribute("aria-pressed", "true");
  await card(page, "Mäkký nádych").click();
  await page.getByTestId("save").click();
  await expect(page.getByTestId("saved")).toHaveText("Všetko je uložené.");
  await expect(page.getByTestId("ideas")).toHaveCount(0);
  const saved = idle.read("songs/900.toml");
  expect(saved.match(/motion = \["settle", "breathe"\]/g)).toHaveLength(2);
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
