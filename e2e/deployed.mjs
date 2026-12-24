// The page of an installed wall-songs, as a person sees it: node deployed.mjs <address> <version>
//
// CF_ACCESS: the token of a public name behind the login of Cloudflare, as JSON with client_id and
// client_secret. AT: the IP address to go to, when the name leads somewhere else from here.
import { chromium } from "@playwright/test";

const [address, version] = process.argv.slice(2);
if (!address || !version) throw new Error("usage: node deployed.mjs <address> <version>");
const { origin, hostname } = new URL(address);
const { CF_ACCESS, AT } = process.env;

const args = AT ? [`--host-resolver-rules=MAP ${hostname} ${AT}`] : [];
const browser = await chromium.launch({ args });
try {
  const context = await browser.newContext();
  if (CF_ACCESS) {
    const token = JSON.parse(CF_ACCESS);
    // The first answer gives the browser a cookie, which the live connection needs.
    await context.route(`${origin}/**`, async (route) => {
      const headers = {
        ...route.request().headers(),
        "CF-Access-Client-Id": token.client_id,
        "CF-Access-Client-Secret": token.client_secret,
      };
      await route.continue({ headers });
    });
  }
  const page = await context.newPage();
  const complaints = [];
  page.on("console", (m) => ["error", "warning"].includes(m.type()) && complaints.push(m.text()));
  page.on("pageerror", (e) => complaints.push(String(e)));
  for (const path of ["/", "/live", "/prepare"]) {
    // `/prepare` asks for what it needs, the other two are told every change.
    const live = path === "/prepare" ? null : page.waitForEvent("websocket", { timeout: 20_000 });
    const answer = await page.goto(origin + path);
    if (answer?.status() !== 200 || new URL(page.url()).origin !== origin)
      throw new Error(`${path}: ${answer?.status()} at ${new URL(page.url()).host}`);
    const told = await (await live)?.waitForEvent("framereceived", { timeout: 20_000 });
    if (path === "/") await page.getByText(`v${version}`).first().waitFor({ timeout: 20_000 });
    console.log(`${path}: 200${told ? `, live, ${told.payload.length} characters` : ""}`);
  }
  if (complaints.length) throw new Error(`the browser complains: ${complaints.join(" | ")}`);
  console.log(`v${version} at ${origin}, the browser complains about nothing`);
} finally {
  await browser.close();
}
