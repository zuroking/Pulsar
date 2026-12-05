// Applies the persisted theme before first paint; dark is the default.
const THEME_KEY = "pulsar.theme";

const stored = localStorage.getItem(THEME_KEY);
document.documentElement.dataset.theme = stored === "light" ? "light" : "dark";
