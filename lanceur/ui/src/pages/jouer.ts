// Page Jouer (maquettes/jouer.html) : en tête, la scène d'accueil avec le choix du profil, le bouton Jouer, la phrase
// du verdict et le résumé des 12 vérifications ; « Jouer quand même… » sous le seul refus des shaders, et « Lancer en
// mode sans échec… » (réglages les plus prudents, profil inchangé) ; puis la partie en cours, la liste des
// vérifications, la fiche du profil (paquet, sauvegardes, image, shaders, taille de rendu) et la dernière partie. La partie tourne en tâche de fond dans jlvi-lanceur.exe : la page relit son état au plus toutes les 5 s,
// sans animation, pour laisser le processeur au jeu.

import { type Page, allerA } from "../coquille.js";
import { bouton, chemin, el, encadre, etiquette, jauge } from "../dom.js";
import { icone } from "../icones.js";
import { texteErreur } from "../tauri.js";
import { duree, t, tv } from "../textes.js";
import { etiquettesPartie } from "./outils.js";
import {
  COMMANDE_TEXTES,
  type BilanVue,
  type ChauffeVue,
  type EssaiVue,
  type EtatPartie,
  type ListeProfils,
  type ProfilVue,
  type VerdictVue,
  bilanDernierePartie,
  choisirProfil,
  essayerProfil,
  etatPartie,
  lancerPartie,
  listerProfils,
  profilAMontrer,
} from "./lanceur.js";
import {
  confirmer,
  deroule,
  detailsEssai,
  listeVerifications,
  phraseVerdict,
  resumeVerifications,
  tonDe,
  verdictDe,
  vueBilan,
} from "./vues-lanceur.js";
import { boutonAssistant, aideDossiers, actionsPartieEnCours, boutonArreterJeu, dernierArret } from "./complements.js";

/** Relecture de l'état de la partie pendant son lancement, puis pendant la partie. */
const RELECTURE_LANCEMENT_MS = 1000;
const RELECTURE_PARTIE_MS = 5000;

/** Image de la scène d'accueil, décorative : un coucher de soleil sur le golfe, dessiné pour JLVI. */
const IMAGE_SCENE = "./images/crepuscule.svg";

/** Nom de l'exe dans le chemin relatif du paquet (bin\larp.exe → larp.exe). */
function nomExe(exe: string): string {
  const morceaux = exe.split(/[\\/]/);
  return morceaux[morceaux.length - 1] ?? exe;
}

function secondesDepuis(unix: number): number {
  return Math.max(0, Math.floor(Date.now() / 1000) - unix);
}

/** Avancement de la préparation des shaders pendant la partie : la ligne dite par la console, et sa barre. */
function avancementChauffe(chauffe: ChauffeVue): HTMLElement {
  const bloc = el("div", "chauffe-direct", el("p", null, chauffe.texte));
  const total = chauffe.total;
  if (total !== null && total > 0) {
    const restants = chauffe.prets ? 0 : Math.min(total, chauffe.restants ?? total);
    bloc.append(jauge(((total - restants) * 100) / total, "progression", chauffe.texte));
  }
  return bloc;
}

class EcranJouer {
  private actif = true;
  private liste: ListeProfils | null = null;
  private profil: ProfilVue | undefined;
  private essai: EssaiVue | null = null;
  private erreurEssai: string | null = null;
  private numeroEssai = 0;
  private essaiMontre = false;
  private partie: EtatPartie | null = null;
  private messagePartie: string | null = null;
  private bilan: BilanVue | null = null;
  private bilanLu = false;
  private minuteur: number | null = null;

  /** Scène d'accueil : choix du profil, nom du profil, action. */
  private readonly sceneContenu = el("div", "scene-contenu");
  private readonly titreProfil = el("div", "scene-titre");
  private readonly action = el("div", "scene-action");
  private readonly zonePartie = el("div", "zone-partie");
  /** Fiche du profil : paquet, sauvegardes, image, shaders. */
  private readonly reste = el("dl", "fiche");
  private readonly sas = el("section", "panneau sas");
  private readonly zoneEssai = el("div", "zone-essai");
  private readonly zoneDerniere = el("section", "panneau derniere");
  private readonly choix = el("select");

  constructor(private readonly conteneur: HTMLElement) {}

  async demarrer(demande: string | undefined): Promise<void> {
    const image = el("img", { classe: "scene-image", src: IMAGE_SCENE, alt: "", draggable: "false" });
    this.conteneur.append(
      el("h1", "cache-visuel", t("onglet.jouer")),
      el("section", "scene", image, this.sceneContenu),
      this.zonePartie,
    );
    try {
      this.liste = await listerProfils();
    } catch (erreur) {
      this.sceneContenu.append(encadre("refus", null, el("p", null, texteErreur(erreur))));
      return;
    }
    if (!this.actif) {
      return;
    }
    if (this.liste.profils.length === 0) {
      this.sceneContenu.append(
        encadre("info", null, el("p", null, tv("profils.aucun", { dossier: this.liste.dossier }))),
        boutonAssistant(),
        bouton(t("onglet.profils"), () => allerA("profils"), "btn", "profils"),
      );
      return;
    }
    this.profil = profilAMontrer(this.liste, demande);
    this.preparerChoix(this.liste);
    const etiquetteChoix = el("label", null, t("jouer.profil"));
    etiquetteChoix.htmlFor = "jouer-profil";
    this.sceneContenu.append(el("div", "scene-choix", etiquetteChoix, this.choix), this.titreProfil, this.action);
    this.conteneur.append(
      el(
        "div",
        "jouer",
        this.sas,
        el("div", "jouer-cote", el("section", "panneau", el("h2", null, t("jouer.profil")), this.reste), this.zoneDerniere),
      ),
      this.zoneEssai,
    );
    this.dessinerFiche();
    this.dessinerSas();
    this.dessinerDerniere();
    await Promise.all([this.relirePartie(), this.faireEssai(), this.relireBilan()]);
  }

  quitter(): void {
    this.actif = false;
    if (this.minuteur !== null) {
      window.clearTimeout(this.minuteur);
      this.minuteur = null;
    }
  }

  private preparerChoix(liste: ListeProfils): void {
    this.choix.id = "jouer-profil";
    for (const profil of liste.profils) {
      const option = el("option", null, `${profil.nom} — ${profil.libelle}`);
      option.value = profil.nom;
      option.selected = profil.nom === this.profil?.nom;
      this.choix.append(option);
    }
    this.choix.addEventListener("change", () => {
      this.profil = liste.profils.find((profil) => profil.nom === this.choix.value);
      if (this.profil !== undefined) {
        choisirProfil(this.profil.nom);
      }
      this.essaiMontre = false;
      this.zoneEssai.replaceChildren();
      void this.faireEssai();
    });
  }

  // ----- Essai à blanc -----------------------------------------------------------------------------------------

  private async faireEssai(): Promise<void> {
    const profil = this.profil;
    if (profil === undefined) {
      return;
    }
    const numero = ++this.numeroEssai;
    this.essai = null;
    this.erreurEssai = null;
    this.dessinerFiche();
    this.dessinerSas();
    try {
      const essai = await essayerProfil(profil.nom);
      if (!this.actif || numero !== this.numeroEssai) {
        return;
      }
      this.essai = essai;
    } catch (erreur) {
      if (!this.actif || numero !== this.numeroEssai) {
        return;
      }
      this.erreurEssai = texteErreur(erreur);
    }
    this.dessinerFiche();
    this.dessinerSas();
    if (this.essaiMontre) {
      this.dessinerEssai();
    }
  }

  private montrerEssai(): void {
    this.essaiMontre = true;
    this.dessinerEssai();
    void this.faireEssai();
  }

  private dessinerEssai(): void {
    this.zoneEssai.replaceChildren(
      this.essai === null ? el("p", "sous", t("jouer.verification_en_cours")) : detailsEssai(this.essai),
    );
  }

  // ----- Fiche du profil ---------------------------------------------------------------------------------------

  private dessinerFiche(): void {
    const profil = this.profil;
    this.reste.replaceChildren();
    this.titreProfil.replaceChildren();
    if (profil === undefined) {
      return;
    }
    this.titreProfil.append(el("p", "nom-profil", profil.nom), el("p", "libelle-profil", profil.libelle));
    const essai = this.essai;
    const statut = (garde: string, motPermis: string): HTMLElement | null => {
      const verdict = essai === null ? undefined : verdictDe(essai, garde);
      if (verdict === undefined) {
        return null;
      }
      return etiquette(tonDe(verdict.statut), verdict.statut === "permis" ? motPermis : verdict.libelle_statut);
    };

    const paquet = el(
      "dd",
      null,
      chemin(profil.paquet),
      el(
        "div",
        "ligne sous",
        el("span", null, tv("jouer.exe_empreinte", { exe: nomExe(profil.exe), sha: profil.sha256_debut })),
        statut("empreinte_exe", t("jouer.paquet_conforme")),
      ),
    );
    const sauvegardes = el(
      "dd",
      null,
      el("div", "ligne", chemin(profil.donnees), statut("sauvegardes", t("jouer.une_copie"))),
      el("p", "sous", tv("jouer.vraies_protegees", { dossier: profil.source })),
    );
    const image = el(
      "dd",
      null,
      el(
        "div",
        "ligne",
        el("strong", null, profil.prereglage),
        profil.code_tiers ? etiquette("avert", t("jouer.code_tiers")) : null,
      ),
      profil.prereglage_description === "" ? null : el("p", "sous", profil.prereglage_description),
      // Variable à risque allumée (LARP_WEATHER_FIX=1) : dite avant de jouer, pas seulement dans l'essai.
      ...profil.risques.map((risque) => encadre("avert", null, el("p", null, risque))),
    );
    const verdictShaders = essai === null ? undefined : verdictDe(essai, "shaders");
    const shaders = el(
      "dd",
      null,
      verdictShaders === undefined
        ? el("span", "sous", t("jouer.verification_en_cours"))
        : el(
            "div",
            "ligne",
            etiquette(tonDe(verdictShaders.statut), verdictShaders.libelle_statut),
            el("span", null, verdictShaders.texte),
          ),
    );
    this.reste.append(
      el("dt", null, t("jouer.paquet")),
      paquet,
      el("dt", null, t("jouer.sauvegardes")),
      sauvegardes,
      el("dt", null, t("jouer.image")),
      image,
      el("dt", null, t("jouer.shaders")),
      shaders,
      el("dt", null, t("jouer.rendu")),
      el("dd", null, el("span", "apercu-rendu", profil.apercu_rendu)),
    );
  }

  // ----- Vérifications et bouton Jouer -------------------------------------------------------------------------

  private dessinerSas(): void {
    const essai = this.essai;
    const partieOuverte = this.partie?.en_cours === true;
    this.sas.replaceChildren(el("div", "panneau-tete", el("h2", null, t("jouer.verifications"))));
    if (this.erreurEssai !== null) {
      this.sas.append(encadre("refus", null, el("p", null, this.erreurEssai)));
    }
    if (essai === null) {
      if (this.erreurEssai === null) {
        this.sas.append(el("p", "sous attente", t("jouer.verification_en_cours")));
      }
    } else {
      const actionsRefus = (verdict: VerdictVue): HTMLElement | null => {
        if (verdict.garde !== "shaders" || !essai.quand_meme_possible || partieOuverte) {
          return null;
        }
        return el(
          "div",
          "actions",
          bouton(t("jouer.bouton_jouer_quand_meme"), () => void this.jouer(true), "btn btn-danger"),
        );
      };
      if (essai.verdicts.some((v) => v.statut === "refus" && /\bS(?:1|5|10)\b/.test(v.regle))) this.sas.append(aideDossiers());
      this.sas.append(listeVerifications(essai.verdicts, actionsRefus));
    }

    const jouer = el(
      "button",
      { type: "button", classe: "btn-jouer" },
      icone("jouer", "ic plein"),
      t("jouer.bouton_jouer"),
    );
    jouer.addEventListener("click", () => void this.jouer(false));
    jouer.disabled = partieOuverte || essai === null || !essai.jouer_permis;
    // Mode sans échec (idée de larpcity #1879) : le même profil, avec les réglages les plus prudents, sans le modifier.
    const sansEchec = bouton(t("jouer.bouton_sans_echec"), () => void this.jouerSansEchec(), "btn btn-scene", "bouclier");
    sansEchec.title = t("jouer.aide_sans_echec");
    sansEchec.disabled = jouer.disabled;
    let phrase: HTMLElement;
    if (partieOuverte) {
      phrase = el("p", "verdict", el("strong", null, t("jouer.une_seule_partie")));
    } else if (essai !== null) {
      phrase = phraseVerdict(essai);
    } else {
      phrase = el("p", "verdict attente", t("jouer.verification_en_cours"));
    }
    this.action.replaceChildren(
      el(
        "div",
        "scene-boutons",
        jouer,
        bouton(t("jouer.bouton_essai"), () => this.montrerEssai(), "btn btn-scene", "essai"),
        sansEchec,
      ),
      phrase,
    );
    if (essai !== null) {
      this.action.append(resumeVerifications(essai));
    }
    this.action.append(el("p", "sous note-scene", t("jouer.pendant_partie")));
  }

  private async jouer(quandMeme: boolean): Promise<void> {
    const profil = this.profil;
    const essai = this.essai;
    if (profil === undefined || essai === null) {
      return;
    }
    if (quandMeme) {
      const accord = await confirmer(
        t("confirmation.jouer_quand_meme.titre"),
        essai.confirmation ?? t("jouer.verdict_quand_meme"),
        t("confirmation.jouer_quand_meme.bouton"),
      );
      if (!accord || !this.actif) {
        return;
      }
    }
    await this.lancer(profil.nom, quandMeme, false);
  }

  /** « Lancer en mode sans échec… » : confirmation, puis la partie avec les réglages les plus prudents. */
  private async jouerSansEchec(): Promise<void> {
    const profil = this.profil;
    if (profil === undefined || this.essai === null) {
      return;
    }
    const accord = await confirmer(
      t("confirmation.sans_echec.titre"),
      tv("confirmation.sans_echec.texte", { profil: profil.nom }),
      t("confirmation.sans_echec.bouton"),
    );
    if (!accord || !this.actif) {
      return;
    }
    await this.lancer(profil.nom, false, true);
  }

  private async lancer(profil: string, quandMeme: boolean, sansEchec: boolean): Promise<void> {
    this.messagePartie = null;
    try {
      this.partie = await lancerPartie(profil, quandMeme, sansEchec);
    } catch (erreur) {
      this.messagePartie = texteErreur(erreur);
    }
    if (!this.actif) {
      return;
    }
    this.dessinerPartie();
    this.dessinerSas();
    this.programmerRelecture();
  }

  // ----- Partie en cours ou terminée ---------------------------------------------------------------------------

  private programmerRelecture(): void {
    if (this.minuteur !== null) {
      window.clearTimeout(this.minuteur);
      this.minuteur = null;
    }
    if (!this.actif || this.partie?.en_cours !== true) {
      return;
    }
    const delai = this.partie.pid === null ? RELECTURE_LANCEMENT_MS : RELECTURE_PARTIE_MS;
    this.minuteur = window.setTimeout(() => void this.relirePartie(), delai);
  }

  private async relirePartie(): Promise<void> {
    let partie: EtatPartie | null;
    try {
      partie = await etatPartie();
    } catch (erreur) {
      if (this.actif) {
        this.messagePartie = texteErreur(erreur);
        this.dessinerPartie();
      }
      return;
    }
    if (!this.actif) {
      return;
    }
    const vientDeFinir = this.partie?.en_cours === true && partie?.en_cours === false;
    this.partie = partie;
    this.dessinerPartie();
    this.dessinerSas();
    this.programmerRelecture();
    if (vientDeFinir) {
      await Promise.all([this.faireEssai(), this.relireBilan()]);
    }
  }

  private dessinerPartie(): void {
    const zone = this.zonePartie;
    zone.replaceChildren();
    if (this.messagePartie !== null) {
      zone.append(encadre("refus", null, el("p", null, this.messagePartie)));
    }
    const partie = this.partie;
    if (partie === null) {
      return;
    }
    if (partie.en_cours) {
      const titre =
        partie.lancee_unix === null
          ? tv("partie.lancement", { profil: partie.profil })
          : tv("partie.en_cours", { profil: partie.profil, duree: duree(secondesDepuis(partie.lancee_unix)) });
      const point = el("span", "point-actif");
      point.setAttribute("aria-hidden", "true");
      const bloc = el("div", "en-cours", el("div", "en-cours-tete", el("h2", null, point, titre), boutonArreterJeu(partie)));
      if (partie.journal !== null) {
        bloc.append(
          el("p", null, tv("partie.journal", { journal: partie.journal, taille_mo: partie.journal_taille_mo ?? "0,0" })),
        );
      }
      // Lanceur 0.4.0 : mode diagnostic actif, mods donnés au jeu.
      const etiquettes = etiquettesPartie(partie);
      if (etiquettes !== null) {
        bloc.append(etiquettes);
      }
      if (partie.chauffe !== null) {
        bloc.append(avancementChauffe(partie.chauffe));
      }
      bloc.append(actionsPartieEnCours(partie));
      bloc.append(el("p", "sous", t("partie.fermer_jlvi")));
      zone.append(bloc);
      return;
    }
    const resultat = el("div", "resultat-partie", dernierArret(partie));
    const rouge = partie.alertes.some((alerte) => alerte.rouge);
    if (partie.refus !== null) {
      resultat.append(encadre("refus", t("partie.refusee"), el("p", null, partie.refus)));
    }
    if (partie.fin !== null) {
      const genre = partie.fin.normale && !rouge ? "ok" : "avert";
      // Raccourci de réparation (repris de vodka 0.7.0) : ouvre la page où agir, sans rien changer soi-même.
      const raccourci = partie.fin.raccourci ?? null;
      resultat.append(
        encadre(
          genre,
          tv("partie.terminee", { code: partie.fin.code }),
          ...partie.fin.diagnostic.map((ligne) => el("p", null, ligne)),
          raccourci === null
            ? null
            : el("div", "actions", bouton(raccourci.libelle, () => allerA(raccourci.page), "btn")),
        ),
      );
    }
    if (partie.alertes.length > 0) {
      resultat.append(
        encadre(
          rouge ? "refus" : "avert",
          t("partie.alertes"),
          el("ul", "puces", ...partie.alertes.map((alerte) => el("li", null, alerte.texte))),
        ),
      );
    }
    if (partie.arret !== null) {
      resultat.append(encadre("refus", null, el("p", null, partie.arret)));
    }
    if (partie.synchro_f10 !== null) {
      const synchro = partie.synchro_f10;
      resultat.append(
        encadre(
          synchro.refus ? "avert" : "info",
          tv("partie.synchro_f10", { profil: synchro.profil }),
          el("ul", "puces", ...synchro.lignes.map((ligne) => el("li", null, ligne))),
        ),
      );
    }
    resultat.append(deroule(partie.lignes));
    zone.append(resultat);
  }

  // ----- Dernière partie ---------------------------------------------------------------------------------------

  private async relireBilan(): Promise<void> {
    try {
      this.bilan = await bilanDernierePartie();
    } catch (erreur) {
      this.bilan = {
        journal: "",
        profil: null,
        date: null,
        titre: null,
        lignes: [texteErreur(erreur)],
        mesure: null,
        shaders_non_prets: false,
        en_cours: false,
      };
    }
    this.bilanLu = true;
    if (this.actif) {
      this.dessinerDerniere();
    }
  }

  private dessinerDerniere(): void {
    const zone = this.zoneDerniere;
    zone.replaceChildren();
    if (!this.bilanLu) {
      zone.hidden = true;
      return;
    }
    zone.hidden = false;
    const bilan = this.bilan;
    if (bilan === null) {
      zone.append(el("p", "sous", t("jouer.aucune_partie")));
      return;
    }
    if (bilan.titre !== null) {
      zone.append(el("div", "panneau-tete", el("h2", null, bilan.titre)));
    }
    zone.append(vueBilan(bilan));
  }
}

let ecran: EcranJouer | null = null;

export const pageJouer: Page = {
  id: "jouer",
  ordre: 10,
  cleOnglet: "onglet.jouer",
  commandeTextes: COMMANDE_TEXTES,
  afficher(conteneur, parametres) {
    ecran?.quitter();
    const nouvel = new EcranJouer(conteneur);
    ecran = nouvel;
    return nouvel.demarrer(parametres["profil"]);
  },
  quitter() {
    ecran?.quitter();
    ecran = null;
  },
};
