// Prépare ui/dist, lu par jlvi-ui/tauri.conf.json (clé frontendDist) : vide le dossier, puis y copie ui/public.
// tsc écrit ensuite main.js dans le même dossier. Aucune dépendance : node:fs et node:url seulement.
import { cpSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";

const dist = fileURLToPath(new URL("../dist", import.meta.url));
const statiques = fileURLToPath(new URL("../public", import.meta.url));

rmSync(dist, { recursive: true, force: true });
cpSync(statiques, dist, { recursive: true });
console.log(`ui : ${statiques} copié dans ${dist}`);
