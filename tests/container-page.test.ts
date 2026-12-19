import { describe, expect, test } from "bun:test";

const pagePath = new URL(
  "../web/src/routes/containers/+page.svelte",
  import.meta.url,
);

async function pageSource() {
  return Bun.file(pagePath).text();
}

describe("Containers page degraded states", () => {
  test("distinguishes disabled, unsupported, unavailable, and available-empty states", async () => {
    const source = await pageSource();
    expect(source).toContain("Docker monitoring disabled");
    expect(source).toContain("Docker monitoring unsupported here");
    expect(source).toContain("Docker unavailable");
    expect(source).toContain("No containers found");
    expect(source).toContain(
      "Docker is available and returned an empty running and stopped",
    );
    expect(source).toContain("Collector disconnected");
    expect(source).toContain("Stale Docker snapshot");
    expect(source).toContain("truncated");
    expect(source).toContain("Docker metadata stale");
    expect(source).toContain("Docker metadata partial");
    expect(source).toContain("Running containers");
    expect(source).toContain("Stopped containers");
    expect(source).toContain("Port data not reported");
    expect(source).toContain("Collected lower bound");
  });
});

describe("Containers page read-only controls", () => {
  test("offers only Refresh and Retry button actions", async () => {
    const source = await pageSource();
    const buttons = source.match(/<Button[\s\S]*?<\/Button>/g) ?? [];
    expect(buttons.length).toBeGreaterThan(0);
    for (const button of buttons) {
      expect(button.includes("Refresh") || button.includes("Retry")).toBeTrue();
    }
    for (const forbidden of [
      "Start container",
      "Stop container",
      "Restart container",
      "Exec container",
      "Delete container",
      "View logs",
      "View environment",
      "View mounts",
      "View secrets",
      "Bind address",
    ]) {
      expect(source).not.toContain(forbidden);
    }
  });
});
