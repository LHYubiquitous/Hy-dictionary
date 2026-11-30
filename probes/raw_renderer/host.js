const fixtures = Object.freeze({
  complex: "../fixtures/complex_raw_entry.html",
  structured: "../fixtures/structured_entry.xhtml",
});
const maxBytes = 128 * 1024;
const raw = document.querySelector("#raw");
const requested = new URLSearchParams(location.search).get("fixture") || "complex";

async function showSource() {
  if (!Object.hasOwn(fixtures, requested)) {
    raw.dataset.state = "rejected";
    raw.textContent = "Unknown fixture";
    return;
  }
  try {
    const response = await fetch(fixtures[requested], { credentials: "omit" });
    if (!response.ok) throw new Error("Fixture unavailable");
    const source = await response.text();
    if (new TextEncoder().encode(source).byteLength > maxBytes) {
      throw new Error("Fixture too large");
    }
    raw.textContent = source;
    raw.dataset.state = "ready";
  } catch {
    raw.dataset.state = "error";
    raw.textContent = "Fixture unavailable";
  }
}

void showSource();
