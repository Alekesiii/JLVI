// Fausse API Tauri de DÉMONSTRATION, pour regarder la fenêtre dans un navigateur sans jlvi-lanceur.exe (captures de
// la refonte). Toutes les données sont INVENTÉES : profils, chemins, mesures, journal et matériel ne viennent d'aucun
// PC. Ce fichier n'est jamais dans ui/dist ni dans une version publiée : seul ui/outils/demo.mjs le copie, dans un
// dossier de démonstration à part, avec textes-demo.js (les textes de jlvi-core/textes/en.json ou fr.json).
//
// Scénario choisi par l'adresse : ?scenario=pret (par défaut), refus, partie, vide. La page vient après le # (#bilans).

(function () {
  "use strict";

  var TEXTES = window.__JLVI_DEMO_TEXTES__ || {};
  // Langue de la démonstration (demo.mjs --langue), rendue par identite_jlvi et par le champ langue de jlvi.json.
  var LANGUE = window.__JLVI_DEMO_LANGUE__ || "en";
  var scenario = new URLSearchParams(location.search).get("scenario") || "pret";
  // ?portable=1 : JLVI en mode portable (jlvi-portable.txt à côté de l'exe, données dans donnees à côté de lui).
  var PORTABLE = new URLSearchParams(location.search).get("portable") === "1";

  function t(cle) {
    return Object.prototype.hasOwnProperty.call(TEXTES, cle) ? TEXTES[cle] : "[" + cle + "]";
  }

  function tv(cle, valeurs) {
    return t(cle).replace(/\{([a-z][a-z0-9_]*)\}/g, function (tout, nom) {
      return Object.prototype.hasOwnProperty.call(valeurs, nom) ? String(valeurs[nom]) : tout;
    });
  }

  // Nombre décimal dans la langue de la démonstration (« 0,58 » ou « 0.58 »).
  function decimal(valeur) {
    return LANGUE === "fr" ? valeur.replace(".", ",") : valeur;
  }

  // Aperçu de la taille de rendu d'un profil, comme jlvi_core::rendu (textes rendu.*).
  function apercuRendu(rendu, sortie, echelle, upscaler, sortieSupposee) {
    var texte = tv("rendu.apercu", {
      rendu: rendu,
      taille_sortie: sortie,
      echelle: decimal(echelle),
      upscaler: t("rendu.upscaler." + upscaler),
    });
    return sortieSupposee ? texte + t("rendu.separateur") + t("rendu.note.ecran") : texte;
  }

  var RACINE = PORTABLE ? "C:\\Outils\\JLVI\\donnees" : "C:\\Jeux\\JLVI";
  var VUE_PORTABLE = PORTABLE
    ? {
        libelle: t("app.mode_portable"),
        detail: tv("app.detail_portable", { fichier: "C:\\Outils\\JLVI\\jlvi-portable.txt", dossier: RACINE }),
      }
    : null;
  var PAQUET = RACINE + "\\paquets\\couche-1.3.1";
  var PAQUET_ESSAI = RACINE + "\\paquets\\couche-1.4.0-rc2";
  var VRAIES = "C:\\Jeux\\Sauvegardes\\jeu";

  function profil(nom, libelle, options) {
    var dossier = nom.toLowerCase().replace(/[^a-z0-9]+/g, "-");
    return {
      nom: nom,
      libelle: libelle,
      origine: null,
      par_defaut: !!options.par_defaut,
      famille: "1.3",
      paquet: options.paquet || PAQUET,
      exe: "bin\\larp.exe",
      sha256_debut: options.sha || "4f1c9a07be52d6e3",
      sha256: (options.sha || "4f1c9a07be52d6e3") + "a81d2c5f90b7e4163d08c2f5e9a71b46d3e0c8f2a5b97d14",
      options_connues: ["--config", "--log"],
      dll_attendues: ["dxcompiler.dll", "dxil.dll", "nvngx_dlss.dll"],
      version_couche: options.version_couche === undefined ? "couche 1.3.1 (demo, 2026-12-12)" : options.version_couche,
      jeu: null,
      donnees: RACINE + "\\copies\\" + dossier,
      source: VRAIES,
      dossiers_proteges: [],
      cache: RACINE + "\\caches\\" + dossier,
      dossier_de_travail: RACINE + "\\travail\\" + dossier,
      prereglage: options.prereglage,
      prereglage_description: t("prereglage." + options.cle_prereglage + ".description"),
      seuil_pipelines: 80000,
      seuil: "80 000",
      variables: [["LARP_LOG_LEVEL", "info"]],
      arguments: ["--config", "jlvi.ini"],
      code_tiers: false,
      risques: [],
      notes: options.notes || [],
      instantanes: options.instantanes || [],
      apercu_rendu: options.apercu_rendu || apercuRendu("1280x720", "2560x1440", "0.5", "dlss", true),
    };
  }

  var PROFILS = [
    profil("Soir net", "Paquet 1.3.1, préréglage Net, génération d'images 2x", {
      par_defaut: scenario !== "refus",
      prereglage: t("prereglage.net.nom"),
      cle_prereglage: "net",
      notes: ["Profil de tous les jours : image nette, 30 i/s tenus en ville."],
      instantanes: ["2026-12-10_2051", "2026-12-09_2207", "2026-12-08_1934"],
    }),
    profil("Banc léger", "Paquet 1.3.1, préréglage Léger, pour les mesures", {
      prereglage: t("prereglage.leger.nom"),
      cle_prereglage: "leger",
      apercu_rendu: apercuRendu("1120x624", "1920x1080", "0.58", "dlss", false),
    }),
    profil("Essai 1.4", "Paquet 1.4.0 en essai, shaders encore à préparer", {
      par_defaut: scenario === "refus",
      paquet: PAQUET_ESSAI,
      version_couche: null,
      sha: "b20e7d4c19a3f856",
      prereglage: t("prereglage.qualite.nom"),
      cle_prereglage: "qualite",
      apercu_rendu: tv("rendu.apercu_taau", { taille_sortie: "2560x1440" }),
    }),
  ];

  function verdict(garde, regle, statut, texte, aide) {
    var libelles = { permis: t("statut.ok"), avertissement: t("statut.avertissement"), refus: t("statut.refus") };
    return { garde: garde, regle: regle, statut: statut, libelle_statut: libelles[statut], texte: texte, aide: aide || null };
  }

  function essai(nom) {
    var p = PROFILS.filter(function (x) { return x.nom === nom; })[0] || PROFILS[0];
    var verdicts = [
      verdict("administrateur", "S2", "permis", t("verif.administrateur")),
      verdict("jeu_ouvert", "S8", "permis", t("verif.jeu_ouvert")),
      verdict("dossier_jeu", "S7", "permis", t("verif.dossier_jeu")),
      verdict("dll", "S10", "permis", t("verif.dll")),
      verdict("empreinte_exe", "S3", "permis", t("verif.empreinte_exe")),
      verdict("sauvegardes", "S1", "permis", t("verif.sauvegardes")),
      verdict("dossiers", "S6", "permis", t("verif.dossiers")),
      verdict("mods", "S5", "permis", t("verif.mods")),
      verdict("archives_jeu", "", "permis", t("verif.archives_jeu")),
    ];
    if (p.nom === "Essai 1.4") {
      verdicts.push(
        verdict(
          "shaders",
          "S9",
          "refus",
          "shaders non prêts : 41 210 pipelines sur 80 000",
          "Ce paquet n'a pas encore fini sa chauffe. Prépare les shaders, ou lance une partie avec « Jouer quand même… » : elle commencera par la compilation.",
        ),
      );
    } else {
      verdicts.push(verdict("shaders", "S9", "permis", tv("verif.shaders", { pipelines: "83 521", seuil: "80 000" })));
    }
    if (p.nom === "Soir net") {
      verdicts[3] = verdict(
        "place",
        "S4",
        "avertissement",
        tv("verif.place", { libre_go: "38", disque: "C:" }),
        "Moins de 50 Go libres : le cache des shaders peut encore grossir pendant la partie.",
      );
    }
    var refus = verdicts.filter(function (v) { return v.statut === "refus"; }).length;
    var avert = verdicts.filter(function (v) { return v.statut === "avertissement"; }).length;
    return {
      profil: p.nom,
      libelle: p.libelle,
      verdicts: verdicts,
      conformes: verdicts.length - refus - avert,
      avertissements: avert,
      refus: refus,
      jouer_permis: refus === 0,
      quand_meme_possible: refus === 1,
      confirmation: refus === 1 ? tv("confirmation.jouer_quand_meme.texte", { pipelines: "41 210", seuil: "80 000" }) : null,
      raison: null,
      lancement: {
        commande: p.paquet + "\\bin\\larp.exe --config jlvi.ini",
        exe: p.paquet + "\\bin\\larp.exe",
        dossier_de_travail: p.dossier_de_travail,
        donnees: p.donnees,
        cache: p.cache,
        variables: [
          { nom: "LARP_SAVE_DIR", valeur: p.donnees, origine: "jlvi" },
          { nom: "LARP_CACHE_DIR", valeur: p.cache, origine: "jlvi" },
          { nom: "LARP_NO_MODS", valeur: "1", origine: "jlvi" },
          { nom: "LARP_DLSS_MODE", valeur: "balanced", origine: "reglage" },
          { nom: "LARP_FRAME_GEN", valeur: "2x", origine: "reglage" },
          { nom: "LARP_LOG_LEVEL", valeur: "info", origine: "profil" },
        ],
        effacees: ["LARP_DEBUG_OVERLAY"],
        code_tiers: [],
        risques: [],
        journal_prevu: RACINE + "\\journaux\\partie-2026-12-11-2104.log",
      },
      lignes: [
        { texte: "Essai à blanc du profil « " + p.nom + " ».", erreur: false },
        { texte: "Paquet " + p.paquet + " : exe conforme (SHA-256 " + p.sha256_debut + "…).", erreur: false },
        { texte: "Copie des sauvegardes : " + p.donnees + ".", erreur: false },
        refus
          ? { texte: "Refus : shaders non prêts (41 210 sur 80 000).", erreur: true }
          : { texte: "Toutes les vérifications passent : la partie pourrait être lancée.", erreur: false },
        { texte: t("essai.fin"), erreur: false },
      ],
      code: refus ? 2 : 0,
    };
  }

  var maintenant = Math.floor(Date.now() / 1000);

  function partieEnCours() {
    return {
      profil: "Soir net",
      quand_meme: false,
      debut_unix: maintenant - 760,
      lancee_unix: maintenant - 754,
      en_cours: true,
      verdicts: [],
      pid: 18432,
      journal: "partie-2026-12-11-2104.log",
      journal_taille_mo: "12,4",
      chauffe: {
        texte: tv("shaders.chauffe.direct.en_cours", { en_cours: "22 317", total: "83 521" }),
        total: 83521,
        restants: 22317,
        prets: false,
      },
      fin: null,
      alertes: [],
      bilan: null,
      synchro_f10: null,
      refus: null,
      arret: null,
      code: null,
      lignes: [],
    };
  }

  var BILAN = {
    journal: "partie-2026-12-10-2051.log",
    profil: "Soir net",
    date: "10/12/2026",
    titre: tv("jouer.derniere_partie", { date: "10/12/2026 à 20:51", profil: "Soir net", duree: "18 min 40 s" }),
    lignes: [],
    mesure: {
      duree: "18 min 40 s",
      vraies_ips: "29,12",
      mediane: "29,6",
      plus_lent: "21,4",
      tenue_pct: 71,
      pire_ms: "118",
      fenetre: "2560 × 1440",
      blocs: 224,
    },
    shaders_non_prets: false,
    en_cours: false,
  };

  function ligneHistorique(journal, date, profilNom, prereglage, valeurs, prets) {
    return {
      journal: journal,
      detail_possible: true,
      date: date,
      profil: profilNom,
      prereglage: prereglage,
      paquet: "4f1c9a07",
      shaders_prets: prets,
      temps_mesure: valeurs[0],
      vraies_ips: valeurs[1],
      vraies_ips_valeur: parseFloat(valeurs[1].replace(",", ".")),
      mediane: valeurs[2],
      plus_lent: valeurs[3],
      tenue: valeurs[4],
      saccades: valeurs[5],
      pire_image: valeurs[6],
      fenetre: "2560 × 1440",
    };
  }

  var HISTORIQUE = {
    fichier: RACINE + "\\bilans\\parties.csv",
    present: true,
    entete_ancien: false,
    parties: [
      ligneHistorique("partie-2026-12-10-2051.log", "10/12 20:51", "Soir net", "Net", ["18 min 40 s", "29,12", "29,6", "21,4", "71 %", "3", "118 ms"], true),
      ligneHistorique("partie-2026-12-09-2207.log", "09/12 22:07", "Soir net", "Net", ["24 min 05 s", "28,74", "29,3", "19,8", "64 %", "5", "142 ms"], true),
      ligneHistorique("partie-2026-12-09-1812.log", "09/12 18:12", "Banc léger", "Léger", ["10 min 00 s", "30,41", "30,9", "24,7", "88 %", "1", "84 ms"], true),
      ligneHistorique("partie-2026-12-08-1934.log", "08/12 19:34", "Soir net", "Net", ["31 min 12 s", "28,90", "29,4", "20,6", "67 %", "4", "131 ms"], true),
      ligneHistorique("partie-2026-12-08-1702.log", "08/12 17:02", "Essai 1.4", "Qualité", ["12 min 30 s", "21,37", "23,8", "9,6", "22 %", "41", "612 ms"], false),
      ligneHistorique("partie-2026-12-07-2240.log", "07/12 22:40", "Banc léger", "Léger", ["10 min 00 s", "30,18", "30,7", "23,9", "85 %", "1", "91 ms"], true),
      ligneHistorique("partie-2026-12-06-2115.log", "06/12 21:15", "Soir net", "Net", ["27 min 48 s", "28,51", "29,1", "18,9", "61 %", "6", "155 ms"], true),
    ],
    moyennes: [
      {
        profil: "Soir net",
        nombre: 4,
        texte: tv("bilans.moyenne", { nombre: 4, profil: "Soir net", vraies_ips: "28,82" }),
        texte_ecart: "De 28,51 à 29,12 selon la partie : l'écart entre deux parties dépasse souvent celui entre deux réglages.",
      },
      {
        profil: "Banc léger",
        nombre: 2,
        texte: tv("bilans.moyenne", { nombre: 2, profil: "Banc léger", vraies_ips: "30,30" }),
        texte_ecart: "Deux parties seulement : trop peu pour conclure.",
      },
    ],
  };

  function detailBilan(journal) {
    var partie = HISTORIQUE.parties.filter(function (p) { return p.journal === journal; })[0] || HISTORIQUE.parties[0];
    return {
      journal: partie.journal,
      lignes: [
        "Partie du " + partie.date + " — " + partie.profil,
        "Médiane des blocs de 5 s : " + partie.mediane + " i/s ; le plus lent : " + partie.plus_lent + " i/s.",
        "Tenue des 30 i/s : " + partie.tenue + " des blocs.",
        "Pire image : " + partie.pire_image + " ; saccades : " + partie.saccades + ".",
        "Temps mesuré : " + partie.temps_mesure + ", menus et pauses exclus.",
        t("bilan.fin.aucune_perte"),
      ],
      vraies_ips: partie.vraies_ips,
      tenue_pct: parseInt(partie.tenue, 10),
      methode: [
        "Seules les images rendues comptent : la génération d'images n'entre pas dans le chiffre.",
        "Les blocs de menu, de pause et de chargement sont écartés.",
        "Une partie lancée avec des shaders non prêts n'entre dans aucune moyenne.",
      ],
    };
  }

  var JOURNAL = {
    fichier: RACINE + "\\jlvi.log",
    present: true,
    plus_anciennes: true,
    entrees: [
      { quand: "11/12 21:04:12", genre: "lancement", message: "Lancement de « Soir net » : couche-1.3.1\\bin\\larp.exe (processus 18432)." },
      { quand: "11/12 21:04:09", genre: "copie", message: "Instantané de la copie « soir-net » avant la partie : 2026-12-11_2104." },
      { quand: "11/12 20:58:41", genre: "refus", message: "Refus de « Essai 1.4 » : shaders non prêts (41 210 sur 80 000)." },
      { quand: "10/12 21:10:02", genre: "fin", message: "Fin de partie de « Soir net » : code de sortie 0, bilan écrit dans parties.csv." },
      { quand: "10/12 20:51:17", genre: "lancement", message: "Lancement de « Soir net » : couche-1.3.1\\bin\\larp.exe (processus 9120)." },
      { quand: "10/12 20:51:15", genre: "suppression", message: "Instantané le plus ancien retiré : 2026-12-01_1922 (5 gardés)." },
      { quand: "09/12 18:22:30", genre: "fin", message: "Fin de partie de « Banc léger » : code de sortie 0." },
      { quand: "09/12 18:12:04", genre: "lancement", message: "Lancement de « Banc léger » : couche-1.3.1\\bin\\larp.exe (processus 7744)." },
      { quand: "08/12 16:55:48", genre: "copie", message: "Copie des sauvegardes vers C:\\Jeux\\JLVI\\copies\\essai-1-4 : 214 fichiers, tailles et SHA-256 vérifiés." },
      { quand: "08/12 16:54:10", genre: "autre", message: "Profil « Essai 1.4 » enregistré depuis profils\\essai-1-4.json." },
    ],
  };

  var DIAGNOSTIC = {
    lignes: [
      { libelle: "Système", valeur: "Windows 11 Famille, 24H2 (build 26100)", connue: true },
      { libelle: "Processeur", valeur: "8 cœurs, 16 processus logiques, 4,2 GHz", connue: true },
      { libelle: "Mémoire", valeur: "32 Go, dont 21,4 Go libres", connue: true },
      { libelle: "Carte graphique", valeur: "NVIDIA GeForce RTX 4070, 12 Go de mémoire vidéo", connue: true },
      { libelle: "Pilote graphique", valeur: "566.36", connue: true },
      { libelle: "Planification du GPU par le matériel", valeur: "activée", connue: true },
      { libelle: "Mode jeu de Windows", valeur: "activé", connue: true },
      { libelle: "Alimentation", valeur: "sur secteur, mode équilibré", connue: true },
      { libelle: "Écran principal", valeur: "2560 × 1440 à 165 Hz", connue: true },
      { libelle: "Disque de la racine", valeur: "C: — SSD NVMe, 412 Go libres", connue: true },
      { libelle: "Résolution du jeu", valeur: "pas encore notée", connue: false },
      // Fichiers d'échange additionnés sur tous les disques, et taille de rendu de chaque profil (12/12).
      {
        libelle: t("diagnostic.echange.libelle"),
        valeur: tv("diagnostic.echange.fixe_total", { taille_mo: LANGUE === "fr" ? "24\u00a0576" : "24,576", fichiers: "2" }),
        connue: true,
      },
      {
        libelle: tv("diagnostic.rendu.libelle", { profil: "Soir net" }),
        valeur: apercuRendu("1280x720", "2560x1440", "0.5", "dlss", true),
        connue: true,
      },
      {
        libelle: tv("diagnostic.rendu.libelle", { profil: "Banc léger" }),
        valeur: apercuRendu("1120x624", "1920x1080", "0.58", "dlss", false),
        connue: true,
      },
      {
        libelle: tv("diagnostic.rendu.libelle", { profil: "Essai 1.4" }),
        valeur: tv("rendu.apercu_taau", { taille_sortie: "2560x1440" }),
        connue: true,
      },
    ],
    conseil:
      "Avec 12 Go de mémoire vidéo, le préréglage Qualité tient sans saccades dans la plupart des scènes. Compare deux ou trois bilans avant de le garder.",
  };

  var CHAUFFE = {
    journal: "partie-2026-12-11-2104.log",
    sous_titre: tv("shaders.chauffe.journal", {
      journal: "partie-2026-12-11-2104.log",
      profil: "Soir net",
      date: "11/12/2026",
      heure: "21:04",
    }),
    verdict: "froid",
    texte: tv("shaders.chauffe.froid_part", { en_cours: "61 204", total: "83 521", pourcent: "73", ecoule: "4 min 10 s" }),
    refaits: tv("shaders.chauffe.refaits", { fait: "61 204", total: "83 521", pourcent: "73" }),
    pourcent_refaits: 73,
    releve: tv("shaders.chauffe.releve", { releve: "83 521" }),
    ligne_en_cours: t("shaders.chauffe.ligne_en_cours"),
  };

  function listeProfils() {
    if (scenario === "vide") {
      return { racine: RACINE, dossier: RACINE + "\\profils", par_defaut: null, profils: [], refuses: [], dossiers_proteges: [VRAIES], instantanes_gardes: 5 };
    }
    return {
      racine: RACINE,
      dossier: RACINE + "\\profils",
      par_defaut: scenario === "refus" ? "Essai 1.4" : "Soir net",
      profils: PROFILS,
      refuses: [
        {
          fichier: "ancien-banc.json",
          raison: "Refus : le dossier de données C:\\Jeux\\JLVI\\copies\\ancien-banc n'existe pas. Importe d'abord une copie depuis l'onglet Profils.",
        },
      ],
      dossiers_proteges: [VRAIES],
      instantanes_gardes: 5,
    };
  }

  // ----- Page Machine : une machine INVENTÉE (portable à deux cartes) et sa configuration proposée -------------------
  var FICHIER_REGLAGES = "%LOCALAPPDATA%\\JLVI\\jlvi.json";
  var RACINE_PAR_DEFAUT = "%LOCALAPPDATA%\\JLVI";
  var CARTE = "NVIDIA GeForce RTX 4070 Laptop GPU";

  function ligneMachine(cle, valeur) {
    return { libelle: t(cle), valeur: valeur, connue: true };
  }

  var MACHINE = {
    lignes: [
      ligneMachine("machine.processeur.libelle", tv("machine.processeur.valeur_hybride", {
        modele: "Processeur Hybride Exemple H", coeurs: 14, coeurs_p: 6, coeurs_e: 8, processeurs: 20,
        avx2: t("machine.present"), sse4a: t("machine.absent"),
      })),
      ligneMachine("machine.carte.libelle", tv("machine.carte.valeur", {
        carte: "Intel(R) Iris(R) Xe Graphics", vram_go: "0,1", pilote: "31.0.101.5186", sorte: t("machine.carte.integree"),
      })),
      ligneMachine("machine.carte.libelle", tv("machine.carte.valeur", {
        carte: CARTE, vram_go: "8", pilote: "581.57", sorte: t("machine.carte.dediee_jeux"),
      })),
      ligneMachine("machine.memoire.libelle", tv("machine.memoire.valeur", { total_go: "32" })),
      ligneMachine("machine.ecran.libelle", tv("diagnostic.ecran.valeur", { taille_sortie: "2560x1600", valeur: "165" })),
      ligneMachine("diagnostic.windows.libelle", tv("diagnostic.windows.valeur", { version: "11 24H2 (26100.2605)" })),
      ligneMachine("diagnostic.disques.libelle", "C: 18 Go libres · D: 412,6 Go libres"),
      ligneMachine("machine.jeu.libelle", "D:\\Jeux\\GTA6"),
    ],
    paquets: [
      "D:\\Jeux\\Couches\\jlvi-0.2\\Larp · bin\\larp.exe · famille jlvi · jeu D:\\Jeux\\GTA6",
      "D:\\Jeux\\Couches\\larp-1.3.1\\Larp · bin\\larp.exe · famille larp",
    ],
    nombre_paquets: 2,
  };

  function decision(cle, valeur, raison) {
    var reglage = valeur.indexOf("=") > 0 || valeur.indexOf("--") === 0;
    return { libelle: t("recommandation.decision." + cle), valeur: valeur, raison: raison, reglage: reglage };
  }

  function proposition(racineDemandee) {
    var racine = racineDemandee ? racineDemandee : RACINE_PAR_DEFAUT;
    var p = { carte: CARTE, vram_go: "8", coeurs_e: 8, processeurs_e: 8, frequence: 165 };
    var reglages = [
      ["--console", "series-s"], ["LARP_UPSCALER", "dlss"], ["LARP_UPSCALER_SCALE", "balanced"],
      ["LARP_FRAME_GENERATION", "2x"], ["LARP_FRAME_GENERATOR", "dlss"], ["LARP_TEXTURE_DETAIL", "1 level down"],
      ["LARP_CORES_BG", "1"], ["LARP_FRAME_RATE", "30"],
    ];
    var json = "{\n  \"format\": 1,\n  \"racine\": " + JSON.stringify(racine) + ",\n  \"dossiers_proteges\": [],\n" +
      "  \"place_libre_minimum_go\": 5,\n  \"dossier_du_jeu\": \"D:\\\\Jeux\\\\GTA6\",\n  \"prereglage\": \"net\",\n" +
      "  \"reglages\": {\n" + reglages.map(function (r) { return "    " + JSON.stringify(r[0]) + ": " + JSON.stringify(r[1]); }).join(",\n") +
      "\n  }\n}";
    return {
      numero: 1,
      fichier: FICHIER_REGLAGES,
      racine: racine,
      existe: scenario !== "premier",
      machine: MACHINE,
      decisions: [
        decision("carte", CARTE, t("recommandation.raison.carte_dediee")),
        decision("console", "--console series-s", tv("recommandation.raison.console_series_s", p)),
        decision("budget_flux", t("recommandation.laisse"), tv("recommandation.raison.budget_tiers_de_la_carte", p)),
        decision("definition", t("recommandation.laisse"), t("recommandation.raison.definition_series_s")),
        decision("upscaler", "LARP_UPSCALER=dlss", tv("recommandation.raison.upscaler_dlss", p)),
        decision("echelle", "LARP_UPSCALER_SCALE=balanced", tv("recommandation.raison.echelle_equilibre", p)),
        decision("generation", "LARP_FRAME_GENERATION=2x, LARP_FRAME_GENERATOR=dlss", tv("recommandation.raison.generation_dlss", p)),
        decision("prereglage", t("prereglage.net.nom"), t("recommandation.raison.prereglage_net")),
        decision("textures", "LARP_TEXTURE_DETAIL=1 level down", t("recommandation.raison.textures_un_cran")),
        decision("coeurs_e", "LARP_CORES_BG=1", tv("recommandation.raison.coeurs_e_utilises", p)),
        decision("images_par_seconde", "LARP_FRAME_RATE=30", tv("recommandation.raison.ips_synchronisation_adaptative", p)),
      ],
      reglages: tv("recommandation.reglages", {
        liste: reglages.map(function (r) { return r[0].indexOf("--") === 0 ? r[0] + " " + r[1] : r[0] + "=" + r[1]; }).join(", "),
      }),
      avertissements: [tv("recommandation.avertissement.place_libre", { libre_go: "18", disque: "C:" })],
      notes: [t("recommandation.note.sans_sse4a")],
      json: json,
    };
  }

  var enCours = scenario === "partie";

  // ----- Page Paramètres : le schéma vient de jlvi-core (ui/demo/schema-demo.json, relu par un test de jlvi-ui),
  // les valeurs sont inventées. ?scenario=refus : chaque écriture est refusée, pour voir le message sous le champ.
  var SCHEMA = window.__JLVI_DEMO_SCHEMA__ || { format: 1, reglages: [], profil: [], variables: [] };

  function memeValeur(a, b) {
    return JSON.stringify(a) === JSON.stringify(b);
  }

  function lecture(description, valeur) {
    var texte;
    if (valeur === null || valeur === undefined) {
      texte = t("parametres.valeur.absente");
      valeur = null;
    } else if (typeof valeur === "object") {
      texte = JSON.stringify(valeur);
    } else {
      texte = String(valeur);
    }
    var copie = {};
    Object.keys(description).forEach(function (cle) { copie[cle] = description[cle]; });
    copie.valeur = valeur;
    copie.texte_valeur = texte;
    copie.est_defaut = (valeur === null && !description.obligatoire) || (description.defaut !== null && memeValeur(valeur, description.defaut));
    return copie;
  }

  function valeursReglages() {
    return {
      format: 1,
      racine: RACINE,
      profil_par_defaut: scenario === "refus" ? "Essai 1.4" : "Soir net",
      dossiers_proteges: [VRAIES],
      drapeau_banc: null,
      place_libre_minimum_go: 5,
      langue: LANGUE,
      dossier_du_jeu: "C:\\Jeux\\GTA6",
      prereglage: "net",
      reglages: { LARP_FRAME_RATE: "30", "--stream-budget": "3977" },
    };
  }

  function valeursProfil(p) {
    return {
      format: 1,
      nom: p.nom,
      libelle: p.libelle,
      origine: null,
      "paquet.dossier": p.paquet,
      "paquet.exe": p.exe,
      "paquet.famille": "larp",
      "paquet.sha256_debut": p.sha256_debut,
      "paquet.sha256": p.sha256,
      "paquet.options_connues": ["LARP_UPSCALER_SCALE", "LARP_FRAME_RATE"],
      "paquet.dll_attendues": p.dll_attendues,
      jeu: null,
      donnees: "{racine}\\donnees\\{nom}",
      source_des_sauvegardes: p.source,
      dossiers_proteges: null,
      cache: "{racine}\\cache\\{nom}-" + p.sha256_debut,
      dossier_de_travail: null,
      prereglage: "net",
      pipelines_minimum: 80000,
      prefixe_journal: null,
      variables: { LARP_CACHE_DIR: "{cache}", LARP_DATA_DIR: "{donnees}", LARP_FRAME_RATE: "30", LARP_UPSCALER_SCALE: "0.58", LARP_REFLEX: "on", LARP_PIPELINE_WAIT_MS: "8", LARP_DISPLAY_MODE: "borderless", LARP_FOV_THIRD_ON_FOOT: "100", LARP_KEYBOARD_LAYOUT: "physical", LARP_SCREENSHOT_DIR: "{racine}\\captures\\{nom}" },
      arguments: ["run", "{jeu}\\game_scarlett_master.exe", "--execute", "--console", "series-s"],
      code_tiers: null,
      notes: p.notes.length > 0 ? p.notes : null,
    };
  }

  function parametresLire() {
    var valeurs = valeursReglages();
    var profils = scenario === "vide" ? [] : PROFILS.map(function (p) { return p.nom; });
    return {
      reglages: { fichier: RACINE + "\\jlvi.json", champs: SCHEMA.reglages.map(function (d) { return lecture(d, valeurs[d.cle]); }) },
      racine: RACINE,
      dossier_profils: RACINE + "\\profils",
      profils: profils,
      refuses: scenario === "vide" ? [] : [{ fichier: "ancien-banc.json", raison: tv("refus.profil_invalide", { profil: "ancien-banc", raison: tv("raison.champ_manquant", { champ: "paquet.exe" }) }) }],
      profil_par_defaut: valeurs.profil_par_defaut,
      export_propose: RACINE + "\\export-reglages.json",
    };
  }

  function parametresProfil(nom) {
    var p = PROFILS.filter(function (x) { return x.nom === nom; })[0] || PROFILS[0];
    var valeurs = valeursProfil(p);
    var variables = Object.keys(valeurs.variables).map(function (variable) {
      var description = SCHEMA.variables.filter(function (d) { return d.cle === "variables." + variable; })[0];
      return lecture(description, valeurs.variables[variable]);
    });
    return {
      nom: p.nom,
      fichier: RACINE + "\\profils\\" + p.nom.toLowerCase().replace(/[^a-z0-9]+/g, "-") + ".json",
      champs: SCHEMA.profil.map(function (d) { return lecture(d, valeurs[d.cle]); }),
      variables: variables,
    };
  }

  function raisonDe(cle) {
    var tous = SCHEMA.reglages.concat(SCHEMA.profil, SCHEMA.variables);
    var description = tous.filter(function (d) { return d.cle === cle; })[0];
    return description ? tv("raison.attendu", { attendu: description.texte_genre }) : t("raison.fichier_json");
  }

  function ecritureParametres(fichier, redemarrage) {
    return function (p) {
      if (scenario === "refus") {
        return Promise.reject({
          genre: "refus",
          cle: "refus.valeur_refusee",
          message: tv("refus.valeur_refusee", {
            champ: p.cle || "fichier",
            valeur: p.saisie || p.fichier || "",
            raison: raisonDe(p.cle),
          }),
        });
      }
      return {
        ecrits: [fichier],
        instantanes: [RACINE + "\\instantanes-reglages\\20261211-204512-001-" + fichier.split("\\").pop()],
        mis_de_cote: [],
        avertissements: [],
        redemarrage: redemarrage,
        nombre: PROFILS.length,
      };
    };
  }

  // Invitation du serveur Discord du projet : dans le lanceur, la constante jlvi_core::communaute::DISCORD.
  var ADRESSE_DISCORD = "https://discord.gg/W9fQn59dgT";

  // Mises à jour : réglage « Rechercher des mises à jour au démarrage » (allumé par défaut, comme dans le lanceur).
  var majAuto = true;
  // Assistant d'import : une source d'exemple, montrée en lecture seule.
  var SOURCE_IMPORT = {
    rang: 0,
    lanceur_id: "vodka",
    lanceur: "vodka",
    dossier: "C:\\Jeux\\vodka\\saves",
    derniere: "11/12/2026 21:04",
    fichiers: "12",
    histoires: 3,
  };

  var COMMANDES = {
    identite_jlvi: function () {
      return { nom: t("app.nom"), version: "0.3.0", libelle_version: tv("a_propos.version", { version: "0.3.0 (demo)" }), langue: LANGUE, portable: VUE_PORTABLE };
    },
    textes_jouer_profils: function () { return TEXTES; },
    textes_interface: function () { return TEXTES; },
    lister_profils: listeProfils,
    essayer_profil: function (p) { return essai(p.profil); },
    lancer_partie: function () { enCours = true; return partieEnCours(); },
    etat_partie: function () { return enCours ? partieEnCours() : null; },
    bilan_derniere_partie: function () { return scenario === "vide" ? null : BILAN; },
    chauffe_shaders: function () { return CHAUFFE; },
    historique_parties: function () { return HISTORIQUE; },
    detail_bilan: function (p) { return detailBilan(p.journal); },
    journal_lanceur: function () { return JOURNAL; },
    diagnostic_pc: function () { return DIAGNOSTIC; },
    // Page Machine et premier lancement : ?scenario=premier n'a pas encore de jlvi.json.
    textes_machine: function () { return TEXTES; },
    etat_configuration: function () { return { existe: scenario !== "premier", fichier: FICHIER_REGLAGES }; },
    releve_machine: function () { return MACHINE; },
    proposer_configuration: function (p) { return proposition(p.racine); },
    enregistrer_configuration: function (p) {
      return {
        fichier: FICHIER_REGLAGES,
        remplacee: !!p.remplacer,
        message: tv(p.remplacer ? "machine.page.remplacee" : "machine.page.enregistree", { fichier: FICHIER_REGLAGES }),
      };
    },
    // ----- Mises à jour (commandes_mises_a_jour.rs) : la démonstration ne fait aucune requête ----------------------
    textes_mises_a_jour: function () { return TEXTES; },
    etat_mises_a_jour: function () {
      return {
        auto: majAuto,
        reseau: t("maj.reseau"),
        dossier: RACINE + "\\mises-a-jour",
        recherche: null,
        telechargement: { etape: "aucun", message: "", pourcent: 0, destination: null, bouton_installer: null },
        installation: null,
      };
    },
    reglage_mises_a_jour: function (p) {
      majAuto = !!p.auto;
      return t(majAuto ? "maj.reglage_allume" : "maj.reglage_coupe");
    },
    rechercher_mises_a_jour: function (p) {
      var vide = { version: null, titre: null, notes: null, page: null, date: null, details: [], bouton_telecharger: null, dossier: null };
      if (p.demarrage && !majAuto) {
        return Object.assign({ etat: "coupee", message: t("maj.coupee") }, vide);
      }
      return Object.assign({ etat: "a_jour", message: tv("maj.a_jour", { version: "0.6.1" }) }, vide);
    },
    // ----- Assistant d'import des sauvegardes (commandes_import.rs) ------------------------------------------------
    textes_import: function () { return TEXTES; },
    assistant_import: function () {
      var sources = scenario === "vide" ? [] : [SOURCE_IMPORT];
      return {
        proposer: false,
        sources: sources,
        message: sources.length ? tv("import.assistant.trouvees", { nombre: sources.length }) : t("import.assistant.aucune"),
        profils: PROFILS.map(function (x) {
          return { nom: x.nom, libelle: x.libelle, copie: RACINE + "\\donnees\\" + x.nom, copie_existe: true };
        }),
        modeles: COMMANDES.modeles_de_profil(),
        dossier_des_copies: RACINE + "\\donnees",
      };
    },
    assistant_import_dossier: function (p) {
      return Object.assign({}, SOURCE_IMPORT, { rang: null, lanceur_id: "dossier", dossier: p.dossier });
    },
    assistant_import_faire: function (p) {
      var profil = p.profil || (p.nouveau && p.nouveau.nom) || "";
      return { etat: "fait", profil: profil, message: tv("import.assistant.fait", { profil: profil }), lignes: [] };
    },
    // ----- Compléments (commandes_partie.rs, commandes_gestion.rs) -----------------------------------------------
    textes_complements: function () { return TEXTES; },
    arreter_jeu: function () {
      enCours = false;
      return {
        texte: tv("partie.arret.demande", { nombre: 1 }) + " " + t("partie.arret.ferme"),
        forcee: false,
        deja_termine: false,
      };
    },
    dernier_bloc_partie: function () {
      if (!enCours) {
        return null;
      }
      return { texte: tv("partie.dernier_bloc", { ips: "29,7", objets: "2\u00a0380" }), ips: "29,7", objets: "2\u00a0380" };
    },
    preparer_shaders: function (p) { return preparation(p.profil); },
    examiner_cache_shaders: function (p) { return examenCache(p.profil); },
    supprimer_cache_shaders: function (p) {
      var examen = examenCache(p.profil);
      return {
        texte: tv("shaders.cache.supprime", { profil: examen.profil, taille_go: "2,3", fichiers: "81\u00a0977", dossier: examen.dossier }),
        dossier: examen.dossier,
      };
    },
    comparer_profils: function (p) { return comparaison(p); },
    suivre_journal: function (p) { return suiteJournal(!!p.debut); },
    copie_assainie: function (p) {
      var fichier = RACINE + "\\journaux\\partage\\" + String(p.journal).replace(/\.log$/, "") + "-assaini.log";
      return {
        fichier: fichier,
        message: tv("journal.assainie.ecrite", { fichier: fichier }),
        remplacements: tv("journal.assainie.remplacements", {
          liste: "<PROFIL_WINDOWS>\u00a0: 12 · <UTILISATEUR>\u00a0: 3 · <PC>\u00a0: 1",
        }),
        coupee: null,
        texte: "[jlvi] Profil : Soir net\n[jlvi] Dossier temporaire : <PROFIL_WINDOWS>\\AppData\\Local\\Temp\n",
      };
    },
    modeles_de_profil: function () {
      return {
        modeles: PROFILS.map(function (x) {
          return { identifiant: "profil:" + x.nom, libelle: tv("profils.creation.existant", { libelle: x.nom + " — " + x.libelle }) };
        }).concat([{ identifiant: "exemple:g7", libelle: tv("profils.creation.exemple", { libelle: "G7 — exemple du dépôt" }) }]),
        aide: tv("profils.creation.aide", { chemin: RACINE + "\\donnees\\<nom>" }),
      };
    },
    creer_profil: function (p) { return profilCree(p.nom, "profils.creation.cree"); },
    examiner_import_profil: function () { return examenImport(); },
    importer_profil: function () { return profilCree("Importe", "profils.import.enregistre"); },
    enregistrer_paquet: function (p) {
      var fichier = RACINE + "\\paquets-enregistres\\" + String(p.profil).toUpperCase() + ".json";
      return {
        profil: p.profil,
        fichiers: 7,
        message: tv("profils.paquet.enregistre", { profil: p.profil, fichiers: 7, fichier: fichier }),
      };
    },
    a_propos: function () { return A_PROPOS; },
    // ----- Page Paramètres (commandes_parametres.rs) -------------------------------------------------------------
    textes_parametres: function () { return TEXTES; },
    parametres_schema: function () { return SCHEMA; },
    parametres_lire: parametresLire,
    parametres_lire_profil: function (p) { return parametresProfil(p.profil); },
    parametres_modifier_reglage: ecritureParametres(RACINE + "\\jlvi.json", "aucun"),
    parametres_reglage_par_defaut: ecritureParametres(RACINE + "\\jlvi.json", "aucun"),
    parametres_modifier_profil: ecritureParametres(RACINE + "\\profils\\soir-net.json", "partie"),
    parametres_profil_par_defaut: ecritureParametres(RACINE + "\\profils\\soir-net.json", "partie"),
    parametres_modifier_lot: ecritureParametres(RACINE + "\\profils\\soir-net.json", "partie"),
    parametres_creer_profil: ecritureParametres(RACINE + "\\profils\\nouveau.json", "aucun"),
    parametres_dupliquer_profil: ecritureParametres(RACINE + "\\profils\\copie.json", "aucun"),
    parametres_renommer_profil: ecritureParametres(RACINE + "\\profils\\autre.json", "partie"),
    parametres_supprimer_profil: ecritureParametres(RACINE + "\\jlvi.json", "aucun"),
    parametres_exporter: ecritureParametres(RACINE + "\\export-reglages.json", "aucun"),
    parametres_importer: ecritureParametres(RACINE + "\\jlvi.json", "partie"),
    // Page Touches.
    textes_touches: function () { return TEXTES; },
    lire_touches: function (p) { return vueTouches(p.profil, null); },
    modifier_touche: function (p) { return modifierTouche(p.profil, p.cle, p.valeur, p.operation); },
    remettre_touches: function (p) { return remettreTouches(p.profil, p.cle); },
    adapter_touches: function (p) { return adapterTouches(p.profil, p.disposition); },
    exporter_touches: function (p) { return exporterTouches(p.profil); },
    importer_touches: function (p) {
      ecrireTouches(p.profil, {}, tv("touches.ecrit.importe", { profil: p.profil }));
      return vueTouches(p.profil, dernierMessageTouches);
    },
    // ----- Page Dépendances (commandes_dependances.rs) et page des versions (commandes_versions.rs) --------------
    textes_dependances: function () { return TEXTES; },
    dependances_profil: function (p) { return dependances(p.profil); },
    page_des_versions: function () {
      return {
        titre: t("versions.titre"),
        texte: t("versions.texte"),
        verification: t("versions.verification"),
        bouton: t("a_propos.page_versions"),
        adresse: "https://github.com/exemple/JLVI/releases",
      };
    },
    ouvrir_page_des_versions: function () {
      return tv("versions.ouverte", { adresse: "https://github.com/exemple/JLVI/releases" });
    },
    verifier_telechargement: function () {
      return {
        titre: tv("sommes.titre_resultat", { fichier: "D:\\Téléchargements\\SHA256SUMS.txt" }),
        lignes: [
          { texte: tv("sommes.conforme", { fichier: "vodka-win64.zip" }), ton: "ok" },
          { texte: tv("sommes.absent", { fichier: "VODKA-Setup.exe" }), ton: "neutre" },
        ],
        verdict: tv("sommes.verdict.conforme", { nombre: "1" }),
        ton: "ok",
      };
    },
    // ----- Serveur Discord du projet (commandes_communaute.rs) : À propos et bas de la barre latérale ------------
    lien_discord: function () {
      return {
        titre: t("communaute.titre"),
        texte: t("communaute.texte"),
        bouton: t("communaute.discord"),
        aide: tv("communaute.aide", { adresse: ADRESSE_DISCORD }),
        adresse: ADRESSE_DISCORD,
      };
    },
    ouvrir_discord: function () {
      return tv("communaute.ouverte", { adresse: ADRESSE_DISCORD });
    },
  };

  // ----- Données inventées de la page Dépendances ---------------------------------------------------------------

  function fichierDep(nom, present, conforme, empreinte) {
    return { nom: nom, present: present, conforme: present ? conforme : null, empreinte: present ? empreinte : null };
  }

  function composantDep(id, composant, libelle, dossier, demande, raison, etat, fichiers, variable) {
    var presents = fichiers.filter(function (f) { return f.present; }).length;
    var textes = {
      conforme: t("dependances.etat.conforme"),
      autre_version: t("dependances.etat.autre_version"),
      incomplet: tv("dependances.etat.incomplet", { presents: presents, total: fichiers.length }),
      absent: t("dependances.etat.absent"),
      non_demande: t("dependances.etat.non_demande"),
    };
    return {
      id: id,
      composant: composant,
      libelle: libelle,
      utilite: t("dependances.utilite." + id),
      dossier: dossier,
      variable: variable || null,
      demande: demande,
      raison: raison || t("dependances.raison.facultatif"),
      etat: etat,
      texte_etat: textes[etat],
      fichiers: fichiers,
    };
  }

  function dependances(demande) {
    var nom = demande || "Soir net";
    var bin = (nom === "Essai 1.4" ? PAQUET_ESSAI : PAQUET) + "\\bin";
    var script = (nom === "Essai 1.4" ? PAQUET_ESSAI : PAQUET) + "\\scripts\\get-runtimes.ps1";
    var raisonDlss = tv("dependances.raison.variable", { variable: "LARP_UPSCALER", valeur: "dlss" });
    var raisonSl = tv("dependances.raison.variable", { variable: "LARP_FRAME_GENERATOR", valeur: "dlss" });
    var composants = [
      composantDep("d3d12", "D3D12", "Microsoft Direct3D 12 Agility SDK 1.620.2", bin + "\\D3D12", true, t("dependances.raison.d3d12"), "conforme",
        [fichierDep("D3D12Core.dll", true, true, "70a6d47d335b4a15")]),
      composantDep("dlss", "DLSS", "NVIDIA DLSS 310.9.16", bin + "\\dlss", true, raisonDlss, "conforme",
        [fichierDep("nvngx_dlss.dll", true, true, "d00b5b0ab29c3ca1")], "LARP_DLSS_PATH"),
      composantDep("dlssrr", "DLSSRR", "NVIDIA DLSS Ray Reconstruction 310.9.16", bin + "\\dlss", false, null, "absent",
        [fichierDep("nvngx_dlssd.dll", false)], "LARP_DLSS_PATH"),
      composantDep("streamline", "Streamline", "NVIDIA Streamline 2.14.16", bin + "\\streamline", true, raisonSl, "incomplet",
        [fichierDep("sl.interposer.dll", true, true, "b1d7395aebd7b972"), fichierDep("sl.common.dll", true, true, "38eea3b4209afc45"),
         fichierDep("sl.dlss_g.dll", false), fichierDep("sl.reflex.dll", true, true, "443577e869352436"),
         fichierDep("sl.pcl.dll", true, true, "5698c38e72231868"), fichierDep("nvngx_dlssg.dll", false)]),
      composantDep("fsr", "FSR", "AMD FidelityFX SDK 2.4.0", bin + "\\fsr", false, null, "autre_version",
        [fichierDep("amd_fidelityfx_loader_dx12.dll", true, false, "4c1e09aa52f7d3b0"),
         fichierDep("amd_fidelityfx_upscaler_dx12.dll", true, false, "9a02be41c7d5e6f3"),
         fichierDep("amd_fidelityfx_framegeneration_dx12.dll", true, false, "e71c58d0a3b94f26")], "LARP_FSR_PATH"),
      composantDep("xess", "XeSS", "Intel XeSS SDK 3.0.2", bin + "\\xess", false, null, "absent",
        [fichierDep("libxess.dll", false), fichierDep("libxess_fg.dll", false), fichierDep("libxell.dll", false)]),
      composantDep("sdl3", "SDL3", "SDL3 3.4.20", bin, false, null, "absent", [fichierDep("SDL3.dll", false)]),
    ];
    var debut = "powershell -NoProfile -ExecutionPolicy Bypass -File \"" + script + "\" -Destination \"" + bin + "\" -Components ";
    return {
      profils: ["Soir net", "Banc léger", "Essai 1.4"],
      profil: nom,
      examen: {
        exe: bin + "\\larp.exe",
        dossier_exe: bin,
        composants: composants,
        a_completer: 1,
        resume: tv("dependances.resume.a_completer", { nombre: 1 }),
        script: script,
        commande_necessaire: debut + "Streamline",
        commande_complete: debut + "DLSSRR,Streamline,FSR,XeSS,SDL3",
      },
      webview: tv("dependances.webview", { version: "131.0.2903.70" }),
    };
  }

  // ----- Données inventées des compléments ----------------------------------------------------------------------

  function dossierDe(nom) {
    return nom.toLowerCase().replace(/[^a-z0-9]+/g, "-");
  }

  function preparation(nom) {
    var pret = nom === "Soir net";
    var lignes = [
      { texte: tv("shaders.preparation.titre", { profil: nom }), erreur: false },
      { texte: t("cli.preparer.hors_partie"), erreur: false },
    ];
    if (pret) {
      lignes.push({ texte: t("cli.preparer.rien_a_preparer"), erreur: false });
    } else {
      lignes.push({ texte: tv("cli.preparer.premiere_partie", { profil: nom }), erreur: false });
      lignes.push({ texte: t("cli.preparer.impossible"), erreur: true });
    }
    return { profil: nom, lignes: lignes, code: pret ? 0 : 3, rien_a_preparer: pret };
  }

  function examenCache(nom) {
    var dossier = RACINE + "\\caches\\" + dossierDe(nom);
    return {
      profil: nom,
      dossier: dossier,
      a_supprimer: true,
      taille_go: "2,3",
      fichiers: "81\u00a0977",
      detail: tv("shaders.cache.detail", { dossier: dossier, taille_go: "2,3", fichiers: "81\u00a0977" }),
      confirmation: tv("confirmation.supprimer_cache.texte", { profil: nom, taille_go: "2,3", dossier: dossier }),
    };
  }

  function comparaison(p) {
    var vue = {
      fichier: RACINE + "\\journaux\\parties.csv",
      present: true,
      profils: ["Soir net", "Banc léger", "Essai 1.4"],
      prereglages: [
        { identifiant: "net", nom: t("prereglage.net.nom") },
        { identifiant: "leger", nom: t("prereglage.leger.nom") },
      ],
      resultat: null,
    };
    if (p.a && p.b) {
      vue.resultat = {
        a: { profil: p.a, parties: 3, ecartees: 0, vraies_ips: "29,12", tenue: "71\u00a0%" },
        b: { profil: p.b, parties: 1, ecartees: 1, vraies_ips: "28,40", tenue: "64\u00a0%" },
        verdict:
          tv("bilans.comparaison.devant", { profil: p.a, autre: p.b, ecart_ips: "0,72", ecart_pct: "2,5" }) +
          " " +
          tv("bilans.comparaison.trop_peu", { profil: p.b, nombre: 1 }),
        suffisant: false,
      };
    }
    return vue;
  }

  var ligneJournal = 0;

  function suiteJournal(debut) {
    var lignes = [];
    if (debut) {
      ligneJournal = 0;
      lignes = [
        "[jlvi:debut] 2026-12-11T20:04:05Z",
        "[jlvi] Profil : Soir net",
        "[jlvi] Paquet : " + PAQUET,
        "[jlvi] Ligne de commande : larp.exe run --execute --console series-s",
        "2026-12-11T20:04:06.120000Z  INFO larp_gpu::host: couche 1.3.1, carte graphique prête",
        "2026-12-11T20:04:09.480000Z  INFO larp_gpu::pipelines: listed=83521 queued=22317",
      ];
    }
    for (var k = 0; k < 4; k++) {
      ligneJournal += 1;
      var secondes = String(10 + ligneJournal * 5).padStart(2, "0");
      lignes.push(
        "2026-12-11T20:16:" + secondes.slice(-2) + ".001000Z  INFO larp_gpu::host: 29.7 fps, 33.6 ms/frame, 2380 draws/frame",
      );
    }
    return {
      dossier: RACINE + "\\journaux",
      journal: "partie-2026-12-11-2104.log",
      en_cours: enCours,
      lignes: lignes,
      debut_coupe: false,
      reprise: false,
      lignes_sautees: 0,
      reste: 0,
    };
  }

  function profilCree(nom, cle) {
    var fichier = RACINE + "\\profils\\" + dossierDe(String(nom || "nouveau")) + ".json";
    return { profil: nom, fichier: fichier, message: tv(cle, { profil: nom, fichier: fichier }) };
  }

  function examenImport() {
    var exe = PAQUET + "\\bin\\larp.exe";
    var sha = "4f1c9a07be52d6e3a81d2c5f90b7e4163d08c2f5e9a71b46d3e0c8f2a5b97d14";
    return {
      profil: "Importe",
      libelle: "Profil reçu d'un ami, paquet 1.3.1",
      avertissement: t("profils.import.avertissement"),
      exe: tv("profils.import.exe", { exe: exe }),
      empreinte: tv("profils.import.empreinte", { sha_complet: sha }),
      empreinte_relevee: tv("profils.import.empreinte_relevee", { sha_complet: sha }),
      verdict_empreinte: t("profils.import.conforme"),
      conforme: true,
      releve_impossible: null,
      refus: null,
      confirmation: tv("profils.import.confirmation", { profil: "Importe", exe: exe }),
    };
  }

  var A_PROPOS = {
    nom: t("app.nom"),
    version: "0.3.0",
    libelle_version: tv("a_propos.version", { version: "0.3.0 (démo)" }),
    construction: t("a_propos.construction_dev"),
    identifiant: null,
    licence: t("a_propos.licence"),
    licence_spdx: tv("a_propos.licence_spdx", { valeur: "GPL-3.0-or-later" }),
    texte_licence:
      "                    GNU GENERAL PUBLIC LICENSE\n                       Version 3, 29 June 2007\n\n" +
      " Démonstration : la fenêtre montre ici le texte complet de LICENSE.",
    remerciements: t("a_propos.credits"),
    credits: [
      "vodka : la base de la couche JLVI.",
      "larp et la communauté LarpCity : la couche de compatibilité d'origine.",
      "MiniXS : sa couche et son lanceur, MiniXS-Launcher.",
      "larp-amd.",
    ],
    reseau: t("a_propos.reseau"),
    donnees: tv("a_propos.donnees", { dossier: RACINE }),
    portable: VUE_PORTABLE === null ? null : VUE_PORTABLE.detail,
  };

  // ----- Page Touches : les touches de la couche (bindings.ini d'un paquet INVENTÉ), en mémoire seulement ---------
  // ?scenario=conflit : Y sur Entrée, en conflit avec A. ?disposition=azerty : carte du clavier d'un AZERTY simulée.
  // ?lecture=physical : la couche lit les lettres par position (KeyboardLayout), « Adapter » est grisé.
  // ?adaptee=azerty : lettres déjà échangées par « Adapter » ; avec ?lecture=physical, le double échange est montré.
  // ?touche=90:z:KeyW : après les clics, un appui simulé (keyCode, key, code), ici la touche Z d'un clavier AZERTY.

  var TOUCHES_PAQUET = [
    ["a_pied", [
      ["MoveUp", "W"], ["MoveDown", "S"], ["MoveLeft", "A"], ["MoveRight", "D"], ["A", "Shift, Enter"], ["Sprint", ""],
      ["X", "Space, X"], ["LS", "Ctrl"], ["RT", "Mouse1"], ["LT", "Mouse2"], ["B", "R, Backspace"], ["LB", "Tab"],
      ["RB", "Q, Mouse5"], ["Y", "F"], ["Focus", "CapsLock, Mouse4"], ["QuickThrow", "G", 1], ["SwitchShoulder", "X", 1],
      ["Dive", "Ctrl", 1],
    ], [["SprintMode", "choix", "tap", ["tap", "holda", "click", "hold"]], ["NativeActions", "interrupteur", "1"]]],
    ["vehicule", [["Handbrake", "Space", 1], ["Headlights", "H", 1], ["VehicleAim", "Mouse2", 1]],
      [["KeyboardDriving", "interrupteur", "1"], ["VehicleAutoCenter", "choix", "auto", ["off", "auto", "on"]]]],
    ["avion", [["AircraftYawLeft", "Q", 1], ["AircraftYawRight", "E", 1]], []],
    ["camera", [["RS", "C, Mouse3"], ["View", "V"], ["RightStickMouse", "Alt", 1], ["LookUp", "I"], ["LookDown", "K"],
      ["LookLeft", "J"], ["LookRight", "L"]], []],
    ["menus", [["Menu", "Esc"], ["DpadUp", "Up"], ["DpadDown", "Down"], ["DpadLeft", "Left"], ["DpadRight", "E, Right"]],
      [["Prompts", "choix", "auto", ["auto", "keys", "xbox", "playstation"]], ["MenuMouse", "interrupteur", "1"]]],
    ["souris", [], [
      ["Enabled", "interrupteur", "1"], ["Sensitivity", "nombre", "0.135", [0.02, 0.5, 0.005]],
      ["NativeAim", "interrupteur", "1"], ["AimSensitivity", "nombre", "0.0015", [0.0004, 0.006, 0.0001]],
      ["InvertY", "interrupteur", "0"], ["WheelWeaponSwitch", "interrupteur", "1"],
      ["ScrollScopeZoom", "interrupteur", "0"],
    ]],
  ];
  // Lecture des lettres (KeyboardLayout), montrée en tête de la page, et adaptation par « Adapter les lettres ».
  var LECTURES = ["auto", "physical", "azerty", "qwertz"];
  var parametresDemo = new URLSearchParams(location.search);
  var lectureTouches = parametresDemo.get("lecture") || "auto";
  var adapteeTouches = parametresDemo.get("adaptee");
  var ECHANGES_DEMO = { azerty: { A: "Q", Q: "A", W: "Z", Z: "W" }, qwertz: { Y: "Z", Z: "Y" } };
  var SOURIS = { Mouse1: "mouse1", Mouse2: "mouse2", Mouse3: "mouse3", Mouse4: "mouse4", Mouse5: "mouse5",
    WheelUp: "wheel_up", WheelDown: "wheel_down" };
  var PAQUET_TOUCHES = PAQUET + "\\bindings.ini";
  var DOSSIER_TOUCHES = RACINE + "\\touches";
  var changementsTouches = { Headlights: "Mouse4" };
  if (scenario === "conflit") {
    changementsTouches.Y = "Enter";
  }
  var dernierMessageTouches = null;

  function segmentTexte(cle) {
    return cle.replace(/([a-z])([A-Z])/g, "$1_$2").toLowerCase();
  }

  function valeurPaquet(cle) {
    for (var g = 0; g < TOUCHES_PAQUET.length; g++) {
      var groupe = TOUCHES_PAQUET[g];
      for (var i = 0; i < groupe[1].length; i++) { if (groupe[1][i][0] === cle) { return groupe[1][i][1]; } }
      for (var j = 0; j < groupe[2].length; j++) { if (groupe[2][j][0] === cle) { return groupe[2][j][2]; } }
    }
    return null;
  }

  function valeurTouches(cle) {
    return Object.prototype.hasOwnProperty.call(changementsTouches, cle) ? changementsTouches[cle] : valeurPaquet(cle);
  }

  function nomsTouches(valeur) {
    return valeur === "" || valeur === "none" ? [] : valeur.split(",").map(function (n) { return n.trim(); });
  }

  function affichageReglage(def, valeur) {
    if (def[1] === "nombre") { return LANGUE === "fr" ? valeur.replace(".", ",") : valeur; }
    if (def[1] === "interrupteur") { return t(valeur === "1" ? "touches.active" : "touches.desactive"); }
    return t("touches.choix." + segmentTexte(def[0]) + "." + valeur);
  }

  function vueTouches(profil, message) {
    var nom = profil || PROFILS[0].nom;
    var conflits = [];
    var tenues = {};
    TOUCHES_PAQUET.forEach(function (groupe) {
      groupe[1].forEach(function (a) {
        if (a[2]) { return; }
        nomsTouches(valeurTouches(a[0])).forEach(function (n) { (tenues[n] = tenues[n] || []).push(a[0]); });
      });
    });
    var enConflit = {};
    Object.keys(tenues).forEach(function (n) {
      if (tenues[n].length > 1) {
        tenues[n].forEach(function (cle) { enConflit[cle + "|" + n] = true; });
        conflits.push(tv("touches.conflit.partage", {
          touche: n,
          liste: tenues[n].map(function (cle) {
            return tv("touches.conflit.action", { action: t("touches.action." + segmentTexte(cle) + ".libelle") });
          }).join(", "),
        }));
      }
    });
    var personnalise = Object.keys(changementsTouches).length > 0;
    var fichier = DOSSIER_TOUCHES + "\\" + nom + ".ini";
    return {
      profils: PROFILS.map(function (p) { return p.nom; }),
      profil: nom,
      aucun_profil: null,
      personnalise: personnalise,
      fichier: tv(personnalise ? "touches.fichier.personnalise" : "touches.fichier.paquet", { profil: nom, fichier: fichier }),
      base: tv("touches.base.paquet", { fichier: PAQUET_TOUCHES }),
      instantanes: DOSSIER_TOUCHES + "\\instantanes",
      remarques: [],
      disposition: {
        fichier: lectureTouches,
        variable: null,
        effective: lectureTouches,
        choix: LECTURES.map(function (v) { return { valeur: v, libelle: t("touches.choix.keyboard_layout." + v) }; }),
        adaptee: adapteeTouches,
        adapter_possible: lectureTouches === "auto",
        double_echange: adapteeTouches !== null && lectureTouches !== "auto",
      },
      partie_en_cours: false,
      groupes: TOUCHES_PAQUET.map(function (groupe) {
        return {
          id: groupe[0],
          libelle: t("touches.groupe." + groupe[0]),
          actions: groupe[1].map(function (a) {
            var valeur = valeurTouches(a[0]);
            var paquet = nomsTouches(a[1]);
            return {
              cle: a[0],
              libelle: t("touches.action." + segmentTexte(a[0]) + ".libelle"),
              description: t("touches.action." + segmentTexte(a[0]) + ".description"),
              une_seule: !!a[2],
              touches: nomsTouches(valeur).map(function (n) {
                return { nom: n, precision: SOURIS[n] ? t("touches.souris." + SOURIS[n]) : null, conflit: !!enConflit[a[0] + "|" + n] };
              }),
              valeur: valeur === "" ? "none" : valeur,
              paquet: tv("touches.valeur_paquet", { defaut: paquet.length ? paquet.join(", ") : t("touches.aucune_touche") }),
              modifiee: valeur !== a[1],
            };
          }),
          reglages: groupe[2].map(function (r) {
            var valeur = valeurTouches(r[0]);
            return {
              cle: r[0],
              libelle: t("touches.reglage." + segmentTexte(r[0]) + ".libelle"),
              description: t("touches.reglage." + segmentTexte(r[0]) + ".description"),
              genre: r[1],
              valeur: valeur,
              valeur_affichee: affichageReglage(r, valeur),
              paquet: tv("touches.valeur_paquet", { defaut: affichageReglage(r, r[2]) }),
              modifie: valeur !== r[2],
              min: r[1] === "nombre" ? r[3][0] : null,
              max: r[1] === "nombre" ? r[3][1] : null,
              pas: r[1] === "nombre" ? r[3][2] : null,
              choix: r[1] === "choix" ? r[3].map(function (v) {
                return { valeur: v, libelle: t("touches.choix." + segmentTexte(r[0]) + "." + v) };
              }) : [],
            };
          }),
        };
      }),
      conflits: conflits,
      problemes: [],
      noms: NOMS_TOUCHES,
      message: message,
    };
  }

  // Noms de la couche par touche virtuelle (lettres, chiffres, touches nommées), comme jlvi_core::touches::catalogue.
  var NOMS_TOUCHES = (function () {
    var noms = [];
    var nommees = { 1: "Mouse1", 2: "Mouse2", 4: "Mouse3", 5: "Mouse4", 6: "Mouse5", 8: "Backspace", 9: "Tab", 13: "Enter",
      16: "Shift", 17: "Ctrl", 18: "Alt", 20: "CapsLock", 27: "Esc", 32: "Space", 37: "Left", 38: "Up", 39: "Right",
      40: "Down", 186: "Semicolon", 188: "Comma", 190: "Period", 191: "Slash", 219: "LBracket", 221: "RBracket" };
    Object.keys(nommees).forEach(function (k) { noms.push({ touche: Number(k), nom: nommees[k] }); });
    for (var c = 48; c <= 57; c++) { noms.push({ touche: c, nom: String.fromCharCode(c) }); }
    for (var l = 65; l <= 90; l++) { noms.push({ touche: l, nom: String.fromCharCode(l) }); }
    for (var f = 1; f <= 12; f++) { noms.push({ touche: 0x6f + f, nom: "F" + f }); }
    return noms;
  })();

  function ecrireTouches(profil, changements, message) {
    Object.keys(changements).forEach(function (cle) { changementsTouches[cle] = changements[cle]; });
    dernierMessageTouches = message + " " + t("touches.ecrit.prochaine_partie");
  }

  function modifierTouche(profil, cle, valeur, operation) {
    if (cle === "KeyboardLayout") {
      var remises = "";
      if (valeur !== "auto" && adapteeTouches !== null) {
        remises = tv("touches.ecrit.remises_qwerty", { cle: adapteeTouches.toUpperCase(), valeur: echangerTouches(adapteeTouches).join(" · ") }) + " ";
        adapteeTouches = null;
      }
      lectureTouches = valeur;
      ecrireTouches(profil, {}, remises + cle + " = " + valeur + ".");
      return vueTouches(profil, dernierMessageTouches);
    }
    if (valeurPaquet(cle) === null) {
      throw new Error(tv("touches.refus.cle_inconnue", { cle: cle }));
    }
    var noms = nomsTouches(valeurTouches(cle));
    if (operation === "ajouter") {
      valeur = noms.concat([valeur]).join(", ");
    } else if (operation === "retirer") {
      var reste = noms.filter(function (n) { return n !== valeur; });
      valeur = reste.length ? reste.join(", ") : "none";
    }
    var change = {};
    change[cle] = valeur;
    ecrireTouches(profil, change, cle + " = " + valeur + ".");
    return vueTouches(profil, dernierMessageTouches);
  }

  // Échange les lettres de chaque action pour une disposition (le refaire le défait) ; rend les changements.
  function echangerTouches(disposition) {
    var echange = ECHANGES_DEMO[disposition];
    var faits = [];
    TOUCHES_PAQUET.forEach(function (groupe) {
      groupe[1].forEach(function (a) {
        var avant = nomsTouches(valeurTouches(a[0]));
        var apres = avant.map(function (n) { return echange[n] || n; });
        if (apres.join(", ") !== avant.join(", ")) {
          changementsTouches[a[0]] = apres.join(", ");
          faits.push(a[0] + " " + avant.join(", ") + " → " + apres.join(", "));
        }
      });
    });
    return faits;
  }

  function remettreTouches(profil, cle) {
    if (cle === null || cle === undefined) {
      changementsTouches = {};
      ecrireTouches(profil, {}, tv("touches.ecrit.tout_defaut", { profil: profil }));
    } else {
      delete changementsTouches[cle];
      ecrireTouches(profil, {}, tv("touches.ecrit.defaut", { cle: cle, valeur: valeurPaquet(cle) }));
    }
    return vueTouches(profil, dernierMessageTouches);
  }

  // Comme jlvi_core::touches : une seule fois, jamais quand la couche lit par position ; « qwerty » défait l'échange.
  function adapterTouches(profil, disposition) {
    if (disposition !== "qwerty" && lectureTouches !== "auto") {
      throw new Error(tv("touches.refus.adapter_par_position", { valeur: lectureTouches }));
    }
    var message = "";
    if (adapteeTouches !== null && adapteeTouches !== disposition) {
      message = tv("touches.ecrit.remises_qwerty", { cle: adapteeTouches.toUpperCase(), valeur: echangerTouches(adapteeTouches).join(" · ") });
      adapteeTouches = null;
    }
    if (disposition !== "qwerty" && adapteeTouches !== disposition) {
      message = (message ? message + " " : "") + tv("touches.ecrit.adapte", { cle: disposition.toUpperCase(), valeur: echangerTouches(disposition).join(" · ") });
      adapteeTouches = disposition;
    }
    ecrireTouches(profil, {}, message || tv("touches.ecrit.inchange", { profil: profil }));
    return vueTouches(profil, dernierMessageTouches);
  }

  function exporterTouches(profil) {
    var fichier = DOSSIER_TOUCHES + "\\exports\\" + profil + "-20261212-143005.ini";
    return {
      fichier: fichier,
      message: tv("touches.ecrit.exporte", { profil: profil, fichier: fichier }),
      texte: "# démonstration\nHeadlights = Mouse4\n",
    };
  }

  var dispositionSimulee = new URLSearchParams(location.search).get("disposition");
  if (dispositionSimulee) {
    var cartes = {
      azerty: { KeyQ: "a", KeyW: "z", KeyY: "y", KeyZ: "w", KeyA: "q" },
      qwertz: { KeyQ: "q", KeyW: "w", KeyY: "z", KeyZ: "y" },
      qwerty: { KeyQ: "q", KeyW: "w", KeyY: "y", KeyZ: "z" },
    };
    var carte = cartes[dispositionSimulee] || {};
    Object.defineProperty(navigator, "keyboard", {
      configurable: true,
      value: { getLayoutMap: function () { return Promise.resolve({ get: function (code) { return carte[code]; } }); } },
    });
  }

  // ?clic=sélecteur|sélecteur : clics simulés après l'affichage (captures d'un état : essai ouvert, confirmation...).
  // ?ouvrir=1 : déplie les déroulés. ?voir=sélecteur : fait défiler la page jusqu'à cet élément, après les clics.
  var clics = (new URLSearchParams(location.search).get("clic") || "").split("|").filter(Boolean);
  var ouvrir = new URLSearchParams(location.search).get("ouvrir") === "1";
  window.addEventListener("load", function () {
    var rang = 0;
    function suivant() {
      if (rang < clics.length) {
        var cible = document.querySelector(clics[rang++]);
        if (cible) {
          cible.click();
        }
        setTimeout(suivant, 250);
      } else {
        if (ouvrir) {
          document.querySelectorAll("details").forEach(function (d) { d.open = true; });
        }
        var voir = new URLSearchParams(location.search).get("voir");
        var cible = voir ? document.querySelector(voir) : null;
        if (cible) {
          cible.scrollIntoView({ block: "start" });
        }
        var appui = (new URLSearchParams(location.search).get("touche") || "").split(":");
        if (appui.length === 3) {
          var evenement = new KeyboardEvent("keydown", { key: appui[1], code: appui[2], bubbles: true });
          Object.defineProperty(evenement, "keyCode", { value: Number(appui[0]) });
          window.dispatchEvent(evenement);
        }
      }
    }
    setTimeout(suivant, 400);
  });

  window.__TAURI__ = {
    core: {
      invoke: function (commande, parametres) {
        var faire = COMMANDES[commande];
        if (!faire) {
          return Promise.reject("Démonstration : commande " + commande + " absente de faux-tauri.js.");
        }
        return new Promise(function (resoudre, rejeter) {
          setTimeout(function () {
            try {
              resoudre(faire(parametres || {}));
            } catch (erreur) {
              rejeter(erreur instanceof Error ? erreur.message : String(erreur));
            }
          }, 15);
        });
      },
    },
  };
})();
