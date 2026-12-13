// Prépare un dossier de DÉMONSTRATION de la fenêtre, pour la regarder dans un navigateur sans jlvi-lanceur.exe :
// copie ui/dist (à construire d'abord : pnpm run build), y ajoute la fausse API Tauri (ui/demo/faux-tauri.js, données
// inventées) et les textes de jlvi-core/textes (en.json, ou fr.json avec --langue fr) avec le schéma des réglages de
// la même langue (ui/demo/schema-demo.en.json ou schema-demo.json), et charge les deux avant main.js dans index.html.
//
//   node outils/demo.mjs <dossier de sortie> [--langue en|fr]     (anglais par défaut, comme le lanceur)
//
// Le dossier de sortie doit être hors de ui/dist et de ui/public : la démonstration n'entre jamais dans la fenêtre
// construite ni dans une version publiée. Ouverture : index.html?scenario=...#jouer, avec un navigateur sans tête
// lancé avec --allow-file-access-from-files (modules ES depuis file://). Aucune dépendance : node:fs, node:path.
import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { relative, resolve, isAbsolute } from "node:path";
import { fileURLToPath } from "node:url";

const ui = fileURLToPath(new URL("..", import.meta.url));
const dist = resolve(ui, "dist");
const publics = resolve(ui, "public");
const sortieDemandee = process.argv[2];
// Langue des textes de la démonstration : --langue en (par défaut) ou --langue fr.
const options = process.argv.slice(3);
const langue = options[0] === "--langue" ? options[1] : options.length === 0 ? "en" : undefined;

if (sortieDemandee === undefined || (langue !== "en" && langue !== "fr")) {
  console.error("usage : node outils/demo.mjs <dossier de sortie, hors de ui/dist et de ui/public> [--langue en|fr]");
  process.exit(2);
}
const sortie = resolve(sortieDemandee);
for (const interdit of [dist, publics, resolve(ui, "src")]) {
  const rel = relative(interdit, sortie);
  if (rel === "" || (!rel.startsWith("..") && !isAbsolute(rel))) {
    console.error(`refus : ${sortie} est dans ${interdit} ; la démonstration reste hors de la fenêtre construite.`);
    process.exit(2);
  }
}
if (!existsSync(resolve(dist, "index.html")) || !existsSync(resolve(dist, "main.js"))) {
  console.error("ui/dist incomplet : lancer d'abord pnpm run build.");
  process.exit(2);
}

rmSync(sortie, { recursive: true, force: true });
cpSync(dist, sortie, { recursive: true });
cpSync(resolve(ui, "demo", "faux-tauri.js"), resolve(sortie, "faux-tauri.js"));
const textes = JSON.parse(readFileSync(resolve(ui, "..", "jlvi-core", "textes", `${langue}.json`), "utf8"));
// Schéma des réglages (page Paramètres), relevé dans jlvi-core dans chaque langue et comparé à lui par un test de
// jlvi-ui : schema-demo.json en français, schema-demo.en.json en anglais.
const schema = JSON.parse(
  readFileSync(resolve(ui, "demo", langue === "fr" ? "schema-demo.json" : "schema-demo.en.json"), "utf8"),
);
writeFileSync(
  resolve(sortie, "textes-demo.js"),
  `// Textes de jlvi-core/textes/${langue}.json et schéma des réglages, pour la démonstration seulement.\n` +
    `window.__JLVI_DEMO_TEXTES__ = ${JSON.stringify(textes)};\nwindow.__JLVI_DEMO_SCHEMA__ = ${JSON.stringify(schema)};\n` +
    `window.__JLVI_DEMO_LANGUE__ = ${JSON.stringify(langue)};\n`,
);
const index = resolve(sortie, "index.html");
const page = readFileSync(index, "utf8");
const module = '<script type="module" src="./main.js"></script>';
if (!page.includes(module)) {
  console.error("index.html : balise de main.js introuvable.");
  process.exit(1);
}
writeFileSync(
  index,
  page.replace(module, `<script src="./textes-demo.js"></script>\n  <script src="./faux-tauri.js"></script>\n  ${module}`),
);
console.log(`démonstration prête : ${sortie}`);
