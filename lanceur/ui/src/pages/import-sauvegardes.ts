// Assistant « Importer mes sauvegardes d'un autre lanceur » (commandes Rust de jlvi-ui/src/commandes_import.rs), pour
// un joueur qui arrive de vodka, LarpCity, larp, MiniXS, larp-amd, VIctory… En trois étapes, dans une boîte de
// dialogue : 1. la source (sauvegardes trouvées sur ce PC, en lecture seule, ou un dossier choisi à la main), 2. le
// profil qui les reçoit (un profil sans copie, ou un nouveau profil ; jamais par-dessus une copie), 3. la confirmation,
// puis la copie vérifiée et son résultat.
//
// L'assistant est proposé de lui-même (propositionImport) quand au moins une source est trouvée et qu'aucun profil n'a
// encore de copie : après l'enregistrement de la configuration sur la page Machine (premier lancement), et en tête de
// la page Profils. Il s'ouvre aussi à tout moment par le bouton de la page Profils (boutonImportSauvegardes).
//
// Textes : commande textes_import (clés listées dans commandes_import.rs, CLES_IMPORT), chargés à la première
// utilisation. La page ne rend que le rang et le dossier montrés d'une source trouvée, le dossier saisi pour un
// dossier choisi à la main, et un nom de profil ou de modèle : Rust revérifie tout avant la copie.

import { allerA } from "../coquille.js";
import { type Enfant, ajouter, bouton, chemin, el, encadre, erreurBloc, etiquette } from "../dom.js";
import { appeler, texteErreur } from "../tauri.js";
import { chargerTextes, t, tv } from "../textes.js";

/** Une source de sauvegardes (SourceVue). */
interface SourceVue {
  rang: number | null;
  lanceur_id: string;
  lanceur: string;
  dossier: string;
  derniere: string;
  fichiers: string;
  histoires: number;
}

/** Un profil et sa copie (ProfilImportVue). */
interface ProfilImportVue {
  nom: string;
  libelle: string;
  copie: string;
  copie_existe: boolean;
}

/** Réponse de assistant_import. */
interface AssistantVue {
  proposer: boolean;
  sources: SourceVue[];
  message: string;
  profils: ProfilImportVue[];
  modeles: { modeles: { identifiant: string; libelle: string }[]; aide: string };
  dossier_des_copies: string;
}

/** Réponse de assistant_import_faire. */
interface ResultatImportVue {
  etat: "fait" | "copie_existe";
  profil: string;
  message: string;
  lignes: string[];
}

/** Le profil qui reçoit les sauvegardes : existant, ou nouveau. */
type Cible =
  | { genre: "profil"; profil: ProfilImportVue }
  | { genre: "nouveau"; paquet: string; jeu: string; nom: string; libelle: string };

let textes: Promise<void> | null = null;
/** La proposition a été écartée (« Plus tard ») ou l'assistant ouvert : elle ne revient pas dans cette session. */
let propositionEcartee = false;

/** Charge les textes de l'assistant, une fois. */
function textesPrets(): Promise<void> {
  if (textes === null) {
    textes = chargerTextes("textes_import").catch(() => {
      textes = null;
    });
  }
  return textes;
}

/** Bouton « Importer mes sauvegardes d'un autre lanceur… » (page Profils). */
export function boutonImportSauvegardes(): HTMLButtonElement {
  const b = bouton("", () => void ouvrirAssistant(), "btn", "dossier");
  b.id = "importer-depuis-un-autre-lanceur";
  void textesPrets().then(() => b.append(t("import.assistant.bouton")));
  return b;
}

/**
 * Proposition de l'assistant, en encadré : seulement si au moins une source est trouvée et qu'aucun profil n'a encore
 * de copie des sauvegardes. La recherche se fait en tâche de fond ; rien ne s'affiche sinon.
 */
export function propositionImport(): HTMLElement {
  const zone = el("div", { "aria-live": "polite" });
  if (propositionEcartee) {
    return zone;
  }
  void (async () => {
    await textesPrets();
    let vue: AssistantVue;
    try {
      vue = await appeler<AssistantVue>("assistant_import", { relire: false });
    } catch {
      // Sans réglages lisibles, rien à proposer : la page le dit elle-même.
      return;
    }
    if (!vue.proposer || propositionEcartee) {
      return;
    }
    const trouvee = vue;
    zone.className = "section";
    zone.replaceChildren(
      encadre(
        "info",
        t("import.assistant.proposition_titre"),
        el("p", null, tv("import.assistant.proposition", { nombre: trouvee.sources.length })),
        el(
          "div",
          "actions",
          bouton(
            t("import.assistant.bouton"),
            () => {
              zone.replaceChildren();
              void ouvrirAssistant(trouvee);
            },
            "btn btn-primaire",
            "dossier",
          ),
          bouton(t("import.assistant.plus_tard"), () => {
            propositionEcartee = true;
            zone.replaceChildren();
          }),
        ),
      ),
    );
  })();
  return zone;
}

/** Ouvre l'assistant, avec la recherche déjà faite si on l'a. */
export async function ouvrirAssistant(vue: AssistantVue | null = null): Promise<void> {
  propositionEcartee = true;
  await textesPrets();
  new Assistant(vue).ouvrir();
}

class Assistant {
  private readonly boite = el("dialog", "boite assistant-import");
  private readonly corps = el("div", { "aria-live": "polite" });
  private readonly pied = el("div", "actions");
  private source: SourceVue | null = null;
  private cible: Cible | null = null;
  private numero = 0;
  private copieEnCours = false;

  constructor(private vue: AssistantVue | null) {}

  ouvrir(): void {
    this.boite.append(el("h3", null, t("import.assistant.titre")), this.corps, this.pied);
    this.boite.addEventListener("cancel", (evenement) => {
      evenement.preventDefault();
      this.fermer();
    });
    document.body.append(this.boite);
    this.boite.showModal();
    void this.etapeSource(false);
  }

  private fermer(): void {
    if (this.copieEnCours) return;
    this.numero++;
    this.boite.close();
    this.boite.remove();
  }

  /** Remplace le contenu et les boutons du bas (Annuler d'abord, l'action principale en dernier). */
  private montrer(contenu: readonly Enfant[], boutons: readonly HTMLButtonElement[]): void {
    this.corps.replaceChildren();
    ajouter(this.corps, ...contenu);
    const annuler = bouton(t("commun.annuler"), () => this.fermer());
    this.pied.replaceChildren(annuler, ...boutons);
    annuler.disabled = this.copieEnCours;
    (boutons.at(-1) ?? annuler).focus();
  }

  private attente(texte: string): HTMLElement {
    return el("p", { classe: "sous attente", role: "status" }, texte);
  }

  /** Ligne d'une source : lanceur, dossier, dernière sauvegarde, fichiers et sauvegardes d'histoire. */
  private resumeSource(source: SourceVue): HTMLElement[] {
    return [
      el("strong", null, source.lanceur),
      el("div", null, chemin(source.dossier)),
      el(
        "p",
        "sous",
        `${source.derniere} · ${source.fichiers} · ${tv("import.assistant.histoires", { nombre: source.histoires })}`,
      ),
    ];
  }

  // ----- 1. Source -----------------------------------------------------------------------------------------------

  private async etapeSource(relire: boolean): Promise<void> {
    const numero = ++this.numero;
    const tete: Enfant[] = [
      el("p", "texte-court", t("import.assistant.intro")),
      encadre("ok", null, el("p", null, el("strong", null, t("import.assistant.garantie")))),
      el("h4", "section", t("import.assistant.etape_source")),
    ];
    if (this.vue === null || relire) {
      this.montrer([...tete, this.attente(t("import.assistant.recherche"))], []);
      try {
        this.vue = await appeler<AssistantVue>("assistant_import", { relire });
      } catch (erreur: unknown) {
        if (numero === this.numero) {
          this.montrer([...tete, erreurBloc(texteErreur(erreur))], []);
        }
        return;
      }
      if (numero !== this.numero) {
        return;
      }
    }
    const vue = this.vue;
    const liste = el(
      "ul",
      "sources-import",
      ...vue.sources.map((source) =>
        el(
          "li",
          "source-import",
          el("div", null, ...this.resumeSource(source)),
          bouton(t("import.assistant.choisir"), () => this.choisirSource(source), "btn btn-primaire"),
        ),
      ),
    );
    const manuel = el("div", { "aria-live": "polite" });
    const ouvrirManuel = (): void => {
      const champ = el("input", { type: "text", id: "import-dossier", spellcheck: "false", autocomplete: "off" });
      const retour = el("div", { "aria-live": "polite" });
      const verifier = (): void => {
        retour.replaceChildren(this.attente(t("commun.patienter")));
        appeler<SourceVue>("assistant_import_dossier", { dossier: champ.value }).then(
          (source) => {
            if (numero === this.numero) {
              this.choisirSource(source);
            }
          },
          (erreur: unknown) => retour.replaceChildren(erreurBloc(texteErreur(erreur))),
        );
      };
      champ.addEventListener("keydown", (evenement) => {
        if (evenement.key === "Enter") {
          verifier();
        }
      });
      manuel.className = "section";
      manuel.replaceChildren(
        el("label", { for: "import-dossier" }, t("import.assistant.dossier_libelle")),
        el("div", "actions", champ, bouton(t("import.assistant.dossier_verifier"), verifier, "btn", "essai")),
        retour,
      );
      champ.focus();
    };
    this.montrer(
      [
        ...tete,
        el("p", "sous", vue.message),
        vue.sources.length === 0 ? null : liste,
        el(
          "div",
          "actions section",
          bouton(t("import.assistant.choisir_dossier"), ouvrirManuel, "btn", "dossier"),
          bouton(t("import.assistant.relancer"), () => void this.etapeSource(true), "btn", "relire"),
        ),
        manuel,
      ],
      [],
    );
    if (vue.sources.length === 0) {
      ouvrirManuel();
    }
  }

  private choisirSource(source: SourceVue): void {
    this.source = source;
    this.etapeProfil();
  }

  // ----- 2. Profil -----------------------------------------------------------------------------------------------

  private etapeProfil(): void {
    const vue = this.vue;
    const source = this.source;
    if (vue === null || source === null) {
      return;
    }
    this.numero++;
    const choix = el("div", { role: "radiogroup", "aria-label": t("import.assistant.etape_profil") });
    const radios: { radio: HTMLInputElement; profil: ProfilImportVue | null }[] = [];
    const radio = (id: string, profil: ProfilImportVue | null, ...libelle: Enfant[]): HTMLElement => {
      const entree = el("input", { type: "radio", name: "import-profil", id });
      radios.push({ radio: entree, profil });
      return el("div", "choix-import", entree, el("label", { for: id }, ...libelle));
    };
    vue.profils.forEach((profil, rang) => {
      choix.append(
        radio(
          `import-profil-${rang}`,
          profil,
          el("strong", null, profil.nom),
          ` — ${profil.libelle} `,
          profil.copie_existe
            ? etiquette("avert", t("import.assistant.a_une_copie"))
            : etiquette("ok", t("import.assistant.sans_copie")),
        ),
      );
    });
    choix.append(radio("import-profil-nouveau", null, el("strong", null, t("import.assistant.nouveau"))));

    const paquet = el("input", { id: "import-paquet", type: "text", spellcheck: "false" });
    const jeu = el("input", { id: "import-jeu", type: "text", spellcheck: "false" });
    const dossier = (action: string, chemin: string | null = null) =>
      appeler<string | null>("assistant_dossiers", { action, chemin });
    const parcourir = (entree: HTMLInputElement): HTMLElement =>
      el("div", "ligne", entree, bouton(t("assistant.browse"), () => {
        void dossier("parcourir").then((value) => {
          if (value) entree.value = value;
        }).catch((e: unknown) => retour.replaceChildren(erreurBloc(texteErreur(e))));
      }, "btn", "dossier"));
    void dossier("detecter").then((value) => {
      if (value && !paquet.value) paquet.value = value;
    }).catch(() => undefined);
    const nom = el("input", { id: "import-nom", type: "text", maxlength: "32", autocomplete: "off", spellcheck: "false" });
    const libelle = el("input", { id: "import-libelle", type: "text", maxlength: "200", autocomplete: "off" });
    const champ = (id: string, texte: string, entree: HTMLElement): HTMLElement =>
      el("div", "contents", el("dt", null, el("label", { for: id }, texte)), el("dd", null, entree));
    const nouveau = el(
      "div",
      "section",
      el(
        "dl",
        "fiche serree",
        champ(paquet.id, t("assistant.paquet"), parcourir(paquet)),
        champ(jeu.id, t("assistant.jeu"), parcourir(jeu)),
        champ("import-nom", t("profils.creation.nom"), nom),
        champ("import-libelle", t("profils.creation.libelle"), libelle),
      ),

    );
    const retour = el("div", { "aria-live": "polite" });

    // Choix de départ : le choix précédent, sinon un nouveau profil indépendant.
    const precedent = this.cible;
    const depart =
      radios.find((r) =>
        precedent === null
          ? r.profil === null
          : precedent.genre === "profil"
            ? r.profil?.nom === precedent.profil.nom
            : r.profil === null,
      ) ?? radios[radios.length - 1];
    if (depart !== undefined) {
      depart.radio.checked = true;
    }
    if (precedent?.genre === "nouveau") {
      paquet.value = precedent.paquet;
      jeu.value = precedent.jeu;
      nom.value = precedent.nom;
      libelle.value = precedent.libelle;
    }
    if (!nom.value) {
      let n = 1;
      const noms = new Set(vue.profils.map((p) => p.nom.toUpperCase()));
      while (noms.has(n === 1 ? "JLVI" : "JLVI-" + n)) n++;
      nom.value = n === 1 ? "JLVI" : "JLVI-" + n;
    }
    const suivreChoix = (): void => {
      nouveau.hidden = !radios.some((r) => r.radio.checked && r.profil === null);
      retour.replaceChildren();
    };
    for (const r of radios) {
      r.radio.addEventListener("change", suivreChoix);
    }
    suivreChoix();

    const choisirNouveau = (): void => {
      const dernier = radios[radios.length - 1];
      if (dernier !== undefined) {
        dernier.radio.checked = true;
      }
      suivreChoix();
      nom.focus();
    };
    const suivant = bouton(
      t("import.assistant.suivant"),
      () => {
        const coche = radios.find((r) => r.radio.checked);
        if (coche === undefined) {
          retour.replaceChildren(erreurBloc(t("import.assistant.choix_profil")));
          return;
        }
        if (coche.profil === null) {
          if (nom.value.trim() === "") {
            retour.replaceChildren(erreurBloc(t("import.assistant.choix_profil")));
            nom.focus();
            return;
          }
          const numero = this.numero;
          suivant.disabled = true;
          void Promise.all([dossier("paquet", paquet.value.trim()), dossier("jeu", jeu.value.trim())])
            .then(([pkg, game]) => {
              if (numero !== this.numero || !coche.radio.checked) return;
              if (!pkg || !game) {
                retour.replaceChildren(erreurBloc(!pkg ? t("assistant.paquet_error") : t("assistant.jeu_error")));
                (!pkg ? paquet : jeu).focus();
                return;
              }
              this.cible = { genre: "nouveau", paquet: pkg, jeu: game, nom: nom.value.trim(), libelle: libelle.value };
              this.etapeConfirmation();
            })
            .catch((e: unknown) => retour.replaceChildren(erreurBloc(texteErreur(e))))
            .finally(() => { suivant.disabled = false; });
          return;
        } else if (coche.profil.copie_existe) {
          // Jamais d'écrasement : nouveau profil ou annulation.
          retour.replaceChildren(this.copieExiste(coche.profil.nom, coche.profil.copie, choisirNouveau));
          return;
        } else {
          this.cible = { genre: "profil", profil: coche.profil };
        }
        this.etapeConfirmation();
      },
      "btn btn-primaire",
    );
    this.montrer(
      [
        el("h4", null, t("import.assistant.etape_profil")),
        el("div", "sous", tv("import.assistant.de", { lanceur: source.lanceur }), " ", chemin(source.dossier)),
        el("p", "sous texte-court", t("import.assistant.profil_aide")),
        vue.profils.length === 0 ? el("p", null, t("import.assistant.aucun_profil")) : null,
        el("div", "section", choix),
        nouveau,
        retour,
      ],
      [bouton(t("import.assistant.retour"), () => void this.etapeSource(false)), suivant],
    );
  }

  /** Le profil a déjà une copie : JLVI ne l'écrase jamais ; nouveau profil ou annulation. */
  private copieExiste(profil: string, copie: string, choisirNouveau: () => void): HTMLElement {
    return encadre(
      "avert",
      null,
      el("p", null, tv("import.assistant.copie_existe", { profil, dossier: copie })),
      el(
        "div",
        "actions",
        bouton(t("import.assistant.nouveau"), choisirNouveau, "btn btn-primaire"),
        bouton(t("commun.annuler"), () => this.fermer()),
      ),
    );
  }

  // ----- 3. Confirmation, copie et résultat -------------------------------------------------------------------------

  private etapeConfirmation(): void {
    const vue = this.vue;
    const source = this.source;
    const cible = this.cible;
    if (vue === null || source === null || cible === null) {
      return;
    }
    this.numero++;
    const vers =
      cible.genre === "profil"
        ? tv("import.assistant.vers_profil", { profil: cible.profil.nom, destination: cible.profil.copie })
        : tv("import.assistant.vers_nouveau", {
            profil: cible.nom,
            libelle: cible.paquet + " · " + cible.jeu,
            destination: `${vue.dossier_des_copies}\\${cible.nom}`,
          });
    this.montrer(
      [
        el("h4", null, t("import.assistant.etape_confirmation")),
        el("p", null, tv("import.assistant.de", { lanceur: source.lanceur })),
        el("div", null, chemin(source.dossier)),
        el("p", "sous", `${source.derniere} · ${source.fichiers}`),
        el("p", "section", vers),
        encadre(
          "ok",
          null,
          el("p", null, el("strong", null, t("import.assistant.garantie"))),
          el("p", null, t("import.assistant.verifications")),
        ),
      ],
      [
        bouton(t("import.assistant.retour"), () => this.etapeProfil()),
        bouton(t("import.assistant.copier"), () => void this.copier(), "btn btn-primaire", "dossier"),
      ],
    );
  }

  private async copier(): Promise<void> {
    const source = this.source;
    const cible = this.cible;
    if (source === null || cible === null) {
      return;
    }
    const numero = ++this.numero;
    if (this.copieEnCours) return;
    this.copieEnCours = true;
    this.montrer([this.attente(t("import.assistant.copie_en_cours"))], []);
    const compteur = el("output", {});
    this.corps.append(compteur);
    const minuterie = window.setInterval(() => {
      void appeler<number | null>("progression_import", {profil: cible.genre === "nouveau" ? cible.nom : cible.profil.nom})
        .then(n => { if (n !== null) compteur.textContent = (n / 1048576).toFixed(1) + " MiB"; }).catch(() => undefined);
    }, 1400);
    let resultat: ResultatImportVue;
    try {
      resultat = await appeler<ResultatImportVue>("assistant_import_faire", {
        demande: {
          source: { rang: source.rang, dossier: source.dossier },
          profil: cible.genre === "profil" ? cible.profil.nom : null,
          nouveau: cible.genre === "nouveau" ? { modele: "jlvi", paquet: cible.paquet, jeu: cible.jeu, nom: cible.nom, libelle: cible.libelle } : null,
        },
      });
      window.clearInterval(minuterie);
      this.copieEnCours = false;
    } catch (erreur: unknown) {
      window.clearInterval(minuterie);
      this.copieEnCours = false;
      if (numero === this.numero) {
        this.montrer([erreurBloc(texteErreur(erreur))], [bouton(t("import.assistant.retour"), () => this.etapeConfirmation())]);
      }
      return;
    }
    if (numero !== this.numero) {
      return;
    }
    if (resultat.etat === "copie_existe") {
      // La copie est apparue entre-temps : rien n'a été fait.
      this.montrer(
        [encadre("avert", null, el("p", null, resultat.message))],
        [
          bouton(
            t("import.assistant.nouveau"),
            () => {
              this.cible = { genre: "nouveau", paquet: "", jeu: "", nom: "", libelle: "" };
              this.etapeProfil();
            },
            "btn btn-primaire",
          ),
        ],
      );
      return;
    }
    // Les profils ont changé : la prochaine ouverture relit la liste.
    this.vue = null;
    const profil = resultat.profil;
    this.montrer(
      [
        encadre(
          "ok",
          t("import.assistant.fait_titre"),
          el("p", null, resultat.message),
          ...resultat.lignes.map((ligne) => el("p", "sous", ligne)),
        ),
      ],
      [
        bouton(
          t("import.assistant.voir_profil"),
          () => {
            this.fermer();
            allerA("profils", { profil });
          },
          "btn btn-primaire",
          "profils",
        ),
      ],
    );
    const fermer = this.pied.firstElementChild;
    if (fermer !== null) {
      fermer.textContent = t("commun.fermer");
    }
  }
}
