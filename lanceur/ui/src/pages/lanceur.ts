// Commandes Rust des pages Jouer et Profils (jlvi-ui/src/commandes_jouer.rs) et forme de leurs réponses. Les textes
// des réponses sont déjà en français et les nombres déjà mis en forme : les pages les affichent tels quels.

import { appeler } from "../tauri.js";

/** Commande qui rend les textes des deux pages. */
export const COMMANDE_TEXTES = "textes_jouer_profils";

export type StatutVerdict = "permis" | "avertissement" | "refus";

/** Un point du protocole du PortWatch Lab (jlvi_core::protocole_lab::Point). */
export interface PointLab {
  id: string;
  conforme: boolean;
  texte: string;
}

/** Vérification du protocole du Lab pour un profil (jlvi_core::protocole_lab::Verification). */
export interface VerificationLab {
  conforme: boolean;
  mode_rt: "active" | "coupe";
  upscaler: "dlss" | "fsr" | "xess" | null;
  titre: string;
  points: PointLab[];
  notes: string[];
}

/** Un point de la vérification avant de tester (jlvi_core::preparation_lab::Point). */
export interface PointPreparation {
  id: string;
  etat: "pret" | "a_faire" | "inconnu";
  texte: string;
  solution: string | null;
}

/** Réponse de preparation_lab. */
export interface PreparationLab {
  profil: string | null;
  points: PointPreparation[];
}

/** Applique le préréglage du protocole du Lab au profil ; rend le message à afficher. */
export function appliquerProtocoleLab(profil: string, rt: "on" | "off", upscaler: string): Promise<string> {
  return appeler<string>("appliquer_protocole_lab", { profil, rt, upscaler });
}

/** Vérification avant de tester pour le Lab, en lecture seule. */
export function preparationLab(profil: string): Promise<PreparationLab> {
  return appeler<PreparationLab>("preparation_lab", { profil });
}

export interface LigneVue {
  texte: string;
  erreur: boolean;
}

export interface VerdictVue {
  garde: string;
  regle: string;
  statut: StatutVerdict;
  libelle_statut: string;
  texte: string;
  aide: string | null;
}

export interface VariableVue {
  nom: string;
  valeur: string;
  origine: "profil" | "reglage" | "jlvi";
}

export interface LancementVue {
  commande: string;
  exe: string;
  dossier_de_travail: string;
  donnees: string;
  cache: string;
  variables: VariableVue[];
  effacees: string[];
  code_tiers: string[];
  /** Avertissements des variables à risque allumées (LARP_WEATHER_FIX=1 : perte de la carte graphique), déjà traduits. */
  risques: string[];
  journal_prevu: string | null;
}

export interface EssaiVue {
  profil: string | null;
  libelle: string | null;
  verdicts: VerdictVue[];
  conformes: number;
  avertissements: number;
  refus: number;
  jouer_permis: boolean;
  quand_meme_possible: boolean;
  confirmation: string | null;
  raison: string | null;
  lancement: LancementVue | null;
  lignes: LigneVue[];
  code: number;
}

export interface FinVue {
  code: string;
  normale: boolean;
  diagnostic: string[];
  /** Raccourci de réparation (repris de vodka 0.7.0) : la page où agir, et le libellé de son bouton ; null sinon. */
  raccourci: RaccourciVue | null;
}

/** Page de la fenêtre où réparer la cause d'une fin de partie (Dépendances, Paramètres, Diagnostic). */
export interface RaccourciVue {
  page: string;
  libelle: string;
}

/** Avancement de la préparation des shaders pendant la partie (ligne dite par la console au même moment). */
export interface ChauffeVue {
  texte: string;
  total: number | null;
  restants: number | null;
  prets: boolean;
}

export interface AlerteVue {
  texte: string;
  rouge: boolean;
}

export interface MesureVue {
  duree: string;
  vraies_ips: string;
  mediane: string;
  plus_lent: string;
  tenue_pct: number;
  pire_ms: string;
  fenetre: string | null;
  blocs: number;
}

export interface BilanVue {
  journal: string;
  profil: string | null;
  date: string | null;
  titre: string | null;
  lignes: string[];
  mesure: MesureVue | null;
  shaders_non_prets: boolean;
  en_cours: boolean;
}

/** Réglages changés en jeu (menu F10), relus par JLVI après la partie et reportés dans le profil. */
export interface SynchroVue {
  profil: string;
  profil_modifie: boolean;
  refus: boolean;
  lignes: string[];
}

export interface EtatPartie {
  profil: string;
  quand_meme: boolean;
  debut_unix: number;
  lancee_unix: number | null;
  en_cours: boolean;
  verdicts: VerdictVue[];
  pid: number | null;
  journal: string | null;
  journal_taille_mo: string | null;
  chauffe: ChauffeVue | null;
  fin: FinVue | null;
  alertes: AlerteVue[];
  bilan: BilanVue | null;
  synchro_f10: SynchroVue | null;
  refus: string | null;
  arret: string | null;
  code: number | null;
  lignes: LigneVue[];
  /** Mode diagnostic actif pour cette partie (lanceur 0.4.0). */
  mode_diagnostic: boolean;
  /** Mods donnés à la couche pour cette partie. */
  mods_actifs: number;
}

export interface ProfilVue {
  nom: string;
  libelle: string;
  origine: string | null;
  par_defaut: boolean;
  famille: string;
  paquet: string;
  exe: string;
  sha256_debut: string;
  sha256: string | null;
  options_connues: string[];
  dll_attendues: string[] | null;
  /** Version de la couche : première ligne du BUILD.txt du paquet ; null sans BUILD.txt lisible. */
  version_couche: string | null;
  jeu: string | null;
  donnees: string;
  source: string;
  dossiers_proteges: string[];
  cache: string;
  dossier_de_travail: string;
  prereglage: string;
  prereglage_description: string;
  seuil_pipelines: number;
  seuil: string;
  variables: [string, string][];
  arguments: string[];
  code_tiers: boolean;
  /** Avertissements des variables à risque que le profil allume (LARP_WEATHER_FIX=1), déjà traduits ; vide d'ordinaire. */
  risques: string[];
  notes: string[];
  instantanes: string[];
  /** Aperçu de la taille de rendu (jlvi_core::rendu), ou le libellé TAAU. */
  apercu_rendu: string;
  /** Protocole du PortWatch Lab, d'après les réglages effectifs du profil (jlvi_core::protocole_lab). */
  protocole_lab: VerificationLab;
  /** Les mêmes points en lignes : titre, points à corriger, points conformes, remarques. */
  protocole_lab_lignes: string[];
}

export interface ProfilRefuse {
  fichier: string;
  raison: string;
}

export interface ListeProfils {
  racine: string;
  dossier: string;
  par_defaut: string | null;
  profils: ProfilVue[];
  refuses: ProfilRefuse[];
  dossiers_proteges: string[];
  instantanes_gardes: number;
}

export function listerProfils(): Promise<ListeProfils> {
  return appeler<ListeProfils>("lister_profils");
}

/** Essai à blanc : les 12 gardes et ce qui serait lancé ; rien n'est lancé ni écrit. */
export function essayerProfil(profil: string): Promise<EssaiVue> {
  return appeler<EssaiVue>("essayer_profil", { profil });
}

/**
 * Lance la partie en tâche de fond ; « quand même » ne passe que le refus des shaders ; « sans échec » lance le profil
 * avec les réglages les plus prudents, sans le modifier (jouer --sans-echec).
 */
export function lancerPartie(profil: string, quandMeme: boolean, sansEchec = false): Promise<EtatPartie> {
  return appeler<EtatPartie>("lancer_partie", { profil, quand_meme: quandMeme, sans_echec: sansEchec });
}

export function etatPartie(): Promise<EtatPartie | null> {
  return appeler<EtatPartie | null>("etat_partie");
}

export function bilanDernierePartie(): Promise<BilanVue | null> {
  return appeler<BilanVue | null>("bilan_derniere_partie");
}

let profilChoisi: string | null = null;

/** Profil choisi dans l'une des deux pages, repris par l'autre le temps de la session. */
export function choisirProfil(nom: string): void {
  profilChoisi = nom;
}

/** Profil à montrer : le choix de la session s'il existe encore, sinon le profil par défaut, sinon le premier. */
export function profilAMontrer(liste: ListeProfils, demande?: string): ProfilVue | undefined {
  const trouver = (nom: string | null | undefined): ProfilVue | undefined =>
    nom === null || nom === undefined
      ? undefined
      : liste.profils.find((profil) => profil.nom.toLowerCase() === nom.toLowerCase());
  return (
    trouver(demande) ??
    trouver(profilChoisi) ??
    liste.profils.find((profil) => profil.par_defaut) ??
    liste.profils[0]
  );
}
