async (page) => {
  const browser = page.context().browser();
  const urls = ["http://127.0.0.1:8134/", "http://127.0.0.1:8135/"];
  const samples = [[], []];
  for (let round = 0; round <= 5; round += 1) {
    for (const index of round % 2 ? [1, 0] : [0, 1]) {
      const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
      try {
        const tab = await context.newPage();
        await tab.goto(urls[index]);
        await tab.locator("#report").filter({ hasText: /\{/ }).waitFor();
        const data = JSON.parse(await tab.locator("#report").innerText());
        if (data.error) throw new Error(data.error);
        if (round > 0) samples[index].push(data);
      } finally {
        await context.close();
      }
    }
  }
  return { browser: browser.version(), viewport: [1280, 720], deviceScaleFactor: 1, samples };
}
