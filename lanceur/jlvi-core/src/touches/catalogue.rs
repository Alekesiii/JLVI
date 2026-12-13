//! Catalogue de `bindings.ini` tel que la couche le lit : noms de touches et de boutons de la souris, actions (boutons
//! de la manette et actions nommées), réglages et fichier par défaut de la couche.
//!
//! Source : `crates/larp-hle/src/modules/gameinput/mnk.rs` de la couche JLVI (fonctions `key`, `vk_name`, `parse`,
//! tables `BUTTONS`, `AXES`, `CONTROLS` et `DEFAULT_BINDINGS_INI`), relu le 12/12/2026, et les bornes des
//! sensibilités de `mouselook.rs` (`set_sensitivity`) et de `settings/menu.rs` (`set_stick_sensitivity`). Le test
//! `catalogue_conforme_a_la_couche` relit `mnk.rs` quand `JLVI_COUCHE_MNK` le donne, et compare ces listes figées à
//! la source ; sans lui, la comparaison est annoncée sautée.
//!
//! **Une touche est une touche virtuelle de Windows**, lue par `GetAsyncKeyState` : pour une lettre, c'est la touche
//! qui porte cette lettre dans la disposition du clavier en service (sur un clavier AZERTY, `W` est la touche marquée
//! W, en bas à gauche). La couche n'a pas de réglage de disposition : les touches du paquet (`W`, `A`, `S`, `D`) sont
//! pensées pour un clavier QWERTY.

/// Touche virtuelle de la molette vers le haut (pseudo-touche de la couche, `WHEEL_UP`).
pub const MOLETTE_HAUT: u8 = 0x0E;
/// Touche virtuelle de la molette vers le bas (pseudo-touche de la couche, `WHEEL_DOWN`).
pub const MOLETTE_BAS: u8 = 0x0F;

/// Noms acceptés par la couche (fonction `key`), en majuscules, avec leur touche virtuelle. Les lettres et chiffres
/// seuls (`A`, `7`) et l'écriture hexadécimale (`0x41`) s'y ajoutent.
pub(crate) const NOMS_ACCEPTES: &[(&str, u8)] = &[
    ("MOUSE1", 1),
    ("LMB", 1),
    ("LEFTMOUSE", 1),
    ("MOUSE2", 2),
    ("RMB", 2),
    ("RIGHTMOUSE", 2),
    ("MOUSE3", 4),
    ("MMB", 4),
    ("MOUSE4", 5),
    ("XBUTTON1", 5),
    ("MOUSE5", 6),
    ("XBUTTON2", 6),
    ("WHEELUP", MOLETTE_HAUT),
    ("WHEELDOWN", MOLETTE_BAS),
    ("BACKSPACE", 8),
    ("BACK", 8),
    ("TAB", 9),
    ("ENTER", 13),
    ("RETURN", 13),
    ("SHIFT", 16),
    ("LSHIFT", 0xA0),
    ("LEFT_SHIFT", 0xA0),
    ("LEFTSHIFT", 0xA0),
    ("RSHIFT", 0xA1),
    ("RIGHT_SHIFT", 0xA1),
    ("RIGHTSHIFT", 0xA1),
    ("CTRL", 17),
    ("CONTROL", 17),
    ("LCTRL", 0xA2),
    ("LCONTROL", 0xA2),
    ("LEFT_CTRL", 0xA2),
    ("LEFTCTRL", 0xA2),
    ("RCTRL", 0xA3),
    ("RCONTROL", 0xA3),
    ("RIGHT_CTRL", 0xA3),
    ("RIGHTCTRL", 0xA3),
    ("ALT", 18),
    ("MENU", 18),
    ("LALT", 0xA4),
    ("LMENU", 0xA4),
    ("LEFT_ALT", 0xA4),
    ("LEFTALT", 0xA4),
    ("RALT", 0xA5),
    ("RMENU", 0xA5),
    ("RIGHT_ALT", 0xA5),
    ("RIGHTALT", 0xA5),
    ("CAPSLOCK", 0x14),
    ("CAPS", 0x14),
    ("ESC", 27),
    ("ESCAPE", 27),
    ("SPACE", 32),
    ("SPACEBAR", 32),
    ("PAGEUP", 0x21),
    ("PGUP", 0x21),
    ("PAGEDOWN", 0x22),
    ("PGDN", 0x22),
    ("END", 0x23),
    ("HOME", 0x24),
    ("LEFT", 37),
    ("ARROW_LEFT", 37),
    ("UP", 38),
    ("ARROW_UP", 38),
    ("RIGHT", 39),
    ("ARROW_RIGHT", 39),
    ("DOWN", 40),
    ("ARROW_DOWN", 40),
    ("INSERT", 0x2D),
    ("INS", 0x2D),
    ("DELETE", 0x2E),
    ("DEL", 0x2E),
    ("NUM0", 0x60),
    ("NUMPAD0", 0x60),
    ("NUM1", 0x61),
    ("NUMPAD1", 0x61),
    ("NUM2", 0x62),
    ("NUMPAD2", 0x62),
    ("NUM3", 0x63),
    ("NUMPAD3", 0x63),
    ("NUM4", 0x64),
    ("NUMPAD4", 0x64),
    ("NUM5", 0x65),
    ("NUMPAD5", 0x65),
    ("NUM6", 0x66),
    ("NUMPAD6", 0x66),
    ("NUM7", 0x67),
    ("NUMPAD7", 0x67),
    ("NUM8", 0x68),
    ("NUMPAD8", 0x68),
    ("NUM9", 0x69),
    ("NUMPAD9", 0x69),
    ("F1", 0x70),
    ("F2", 0x71),
    ("F3", 0x72),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F6", 0x75),
    ("F7", 0x76),
    ("F8", 0x77),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
    ("SEMICOLON", 0xBA),
    ("EQUALS", 0xBB),
    ("PLUS", 0xBB),
    ("COMMA", 0xBC),
    ("MINUS", 0xBD),
    ("PERIOD", 0xBE),
    ("DOT", 0xBE),
    ("SLASH", 0xBF),
    ("GRAVE", 0xC0),
    ("TILDE", 0xC0),
    ("LBRACKET", 0xDB),
    ("BACKSLASH", 0xDC),
    ("RBRACKET", 0xDD),
    ("QUOTE", 0xDE),
    ("APOSTROPHE", 0xDE),
];

/// Nom que la couche écrit pour une touche virtuelle (fonction `vk_name`), hors lettres, chiffres, pavé numérique
/// (`Num0` à `Num9`) et touches de fonction (`F1` à `F12`).
pub(crate) const NOMS_ECRITS: &[(u8, &str)] = &[
    (1, "Mouse1"),
    (2, "Mouse2"),
    (4, "Mouse3"),
    (5, "Mouse4"),
    (6, "Mouse5"),
    (MOLETTE_HAUT, "WheelUp"),
    (MOLETTE_BAS, "WheelDown"),
    (8, "Backspace"),
    (9, "Tab"),
    (13, "Enter"),
    (16, "Shift"),
    (0xA0, "LShift"),
    (0xA1, "RShift"),
    (17, "Ctrl"),
    (0xA2, "LCtrl"),
    (0xA3, "RCtrl"),
    (18, "Alt"),
    (0xA4, "LAlt"),
    (0xA5, "RAlt"),
    (0x14, "CapsLock"),
    (27, "Esc"),
    (32, "Space"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (37, "Left"),
    (38, "Up"),
    (39, "Right"),
    (40, "Down"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0xBA, "Semicolon"),
    (0xBB, "Equals"),
    (0xBC, "Comma"),
    (0xBD, "Minus"),
    (0xBE, "Period"),
    (0xBF, "Slash"),
    (0xC0, "Grave"),
    (0xDB, "LBracket"),
    (0xDC, "Backslash"),
    (0xDD, "RBracket"),
    (0xDE, "Quote"),
];

/// Touche virtuelle d'un nom, comme la fonction `key` de la couche : casse ignorée, espaces autour retirés ; une
/// lettre ou un chiffre seul, `0x01` à `0xFE`, ou un nom de [`NOMS_ACCEPTES`]. `None` : la couche refuserait le
/// fichier entier.
pub fn touche_virtuelle(nom: &str) -> Option<u8> {
    let nom = nom.trim().to_ascii_uppercase();
    if nom.len() == 1 && nom.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(nom.as_bytes()[0]);
    }
    if let Some(hexa) = nom.strip_prefix("0X") {
        return u8::from_str_radix(hexa, 16).ok().filter(|v| *v > 0 && *v < 255);
    }
    NOMS_ACCEPTES
        .iter()
        .find(|(accepte, _)| *accepte == nom)
        .map(|(_, touche)| *touche)
}

/// Nom d'une touche virtuelle, comme la fonction `vk_name` de la couche : celui que JLVI écrit.
pub fn nom_de_touche(touche: u8) -> String {
    if touche.is_ascii_uppercase() || touche.is_ascii_digit() {
        return (touche as char).to_string();
    }
    match touche {
        0x60..=0x69 => format!("Num{}", touche - 0x60),
        0x70..=0x7B => format!("F{}", touche - 0x6F),
        _ => NOMS_ECRITS
            .iter()
            .find(|(virtuelle, _)| *virtuelle == touche)
            .map_or_else(|| format!("0x{touche:02X}"), |(_, nom)| (*nom).to_owned()),
    }
}

/// Toutes les touches qui ont un nom (lettres, chiffres, touches nommées), avec ce nom, dans l'ordre des touches
/// virtuelles : la fenêtre s'en sert pour nommer la touche appuyée (`KeyboardEvent.keyCode`, la touche virtuelle de
/// Windows sous WebView2).
pub fn touches_nommees() -> Vec<(u8, String)> {
    (1..=254u8)
        .filter(|touche| {
            touche.is_ascii_uppercase()
                || touche.is_ascii_digit()
                || (0x60..=0x69).contains(touche)
                || (0x70..=0x7B).contains(touche)
                || NOMS_ECRITS.iter().any(|(virtuelle, _)| virtuelle == touche)
        })
        .map(|touche| (touche, nom_de_touche(touche)))
        .collect()
}

/// Indique un bouton de la souris ou un cran de la molette.
pub fn est_souris(touche: u8) -> bool {
    matches!(touche, 1 | 2 | 4 | 5 | 6 | MOLETTE_HAUT | MOLETTE_BAS)
}

/// Deux touches se recouvrent : la même, ou une touche de modification générale et l'un de ses côtés (`Shift` est
/// tenu dès que `LShift` l'est, la couche le lit ainsi).
pub fn se_recouvrent(a: u8, b: u8) -> bool {
    let cotes = |touche: u8| -> [u8; 2] {
        match touche {
            0x10 => [0xA0, 0xA1],
            0x11 => [0xA2, 0xA3],
            0x12 => [0xA4, 0xA5],
            _ => [touche, touche],
        }
    };
    a == b || cotes(a).contains(&b) || cotes(b).contains(&a)
}

/// Une touche aussi prise par la couche elle-même pendant la partie, avec la clé du texte qui dit pour quoi.
pub fn raccourci_de_la_couche(touche: u8) -> Option<&'static str> {
    Some(match touche {
        0x74 => "touches.raccourci.f5",
        0x75 => "touches.raccourci.f6",
        0x76 => "touches.raccourci.f7",
        0x77 => "touches.raccourci.f8",
        0x78 => "touches.raccourci.f9",
        0x79 => "touches.raccourci.f10",
        0xDB | 0xDD => "touches.raccourci.crochets",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Actions et réglages
// ---------------------------------------------------------------------------------------------------------------

/// Groupe d'affichage, dans l'ordre de la page Touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Groupe {
    APied,
    Vehicule,
    Avion,
    Camera,
    Menus,
    Souris,
}

impl Groupe {
    /// Les groupes, dans l'ordre d'affichage.
    pub const TOUS: [Groupe; 6] = [
        Groupe::APied,
        Groupe::Vehicule,
        Groupe::Avion,
        Groupe::Camera,
        Groupe::Menus,
        Groupe::Souris,
    ];

    /// Identifiant du groupe (`a_pied`, `vehicule`…), aussi celui de sa clé de texte `touches.groupe.<id>`.
    pub fn identifiant(self) -> &'static str {
        match self {
            Groupe::APied => "a_pied",
            Groupe::Vehicule => "vehicule",
            Groupe::Avion => "avion",
            Groupe::Camera => "camera",
            Groupe::Menus => "menus",
            Groupe::Souris => "souris",
        }
    }
}

/// Contextes de jeu où une action nommée agit (masque de bits), pour les conflits.
pub mod contexte {
    /// À pied, hors de l'eau.
    pub const PIED: u8 = 1;
    /// Au volant d'un véhicule terrestre ou d'un bateau.
    pub const VEHICULE: u8 = 2;
    /// Aux commandes d'un avion ou d'un hélicoptère.
    pub const AVION: u8 = 4;
    /// Dans l'eau.
    pub const NAGE: u8 = 8;
}

/// Portée d'une action : comment la couche l'applique, pour juger un partage de touche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Portee {
    /// Bouton, gâchette ou direction de la manette : la touche le presse partout.
    Manette,
    /// Action propre à un contexte, qui **retire** la touche aux boutons de la manette dans ce contexte (frein à main,
    /// lacet de l'avion, changement d'épaule) : la partager avec un bouton de la manette est voulu.
    Prioritaire(u8),
    /// Action native de la couche dans un contexte, qui s'ajoute aux boutons de la manette sans les retirer (phares,
    /// lancer rapide, plongée, visée en véhicule).
    Native(u8),
}

/// Combien de touches une action accepte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    /// Une liste de touches séparées par des virgules, ou `none`.
    Plusieurs,
    /// Une seule touche, ou `none` : une liste ferait refuser le fichier entier par la couche.
    Une,
}

/// Une action de `bindings.ini`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    /// Nom dans `bindings.ini` (`MoveUp`, `A`, `Headlights`…).
    pub cle: &'static str,
    /// Autres noms acceptés par la couche (`YawLeft`…).
    pub alias: &'static [&'static str],
    pub groupe: Groupe,
    pub nature: Nature,
    pub portee: Portee,
    /// Valeur quand la ligne manque du fichier (fonction `parse` de la couche) : `none` pour un bouton de la manette.
    pub si_absente: &'static str,
}

/// Genre d'un réglage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Genre {
    /// Nombre décimal (point décimal dans le fichier), borné ; `pas` et `curseur` règlent le curseur de la fenêtre.
    Nombre {
        min: f64,
        max: f64,
        pas: f64,
        decimales: usize,
        /// Bornes du curseur (celles du menu F10 de la couche), plus étroites que celles du fichier.
        curseur: (f64, f64),
    },
    /// `1` ou `0` (la couche lit aussi `on`, `true`, `yes`, `off`, `false`, `no`).
    Interrupteur,
    /// Une valeur parmi une liste ; `alias` donne les autres écritures que la couche accepte, et leur valeur.
    Choix {
        valeurs: &'static [&'static str],
        alias: &'static [(&'static str, &'static str)],
    },
}

/// Un réglage de `bindings.ini`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reglage {
    pub cle: &'static str,
    pub alias: &'static [&'static str],
    pub groupe: Groupe,
    pub genre: Genre,
    /// Valeur quand la ligne manque du fichier (fonction `parse` de la couche).
    pub si_absent: &'static str,
    /// Une valeur que la couche ne prend pas est seulement ignorée (dite au journal, sa valeur si absent), au lieu de
    /// lui faire refuser tout le fichier : `KeyboardLayout` et `ScrollScopeZoom`.
    pub invalide_ignoree: bool,
}

const fn action(cle: &'static str, groupe: Groupe, nature: Nature, portee: Portee, si_absente: &'static str) -> Action {
    Action {
        cle,
        alias: &[],
        groupe,
        nature,
        portee,
        si_absente,
    }
}

const fn bouton(cle: &'static str, groupe: Groupe) -> Action {
    action(cle, groupe, Nature::Plusieurs, Portee::Manette, "none")
}

const fn avec_alias(mut action: Action, alias: &'static [&'static str]) -> Action {
    action.alias = alias;
    action
}

use contexte::{AVION, NAGE, PIED, VEHICULE};

/// Les actions connues, dans l'ordre de la page Touches (groupe par groupe).
pub const ACTIONS: &[Action] = &[
    // À pied.
    bouton("MoveUp", Groupe::APied),
    bouton("MoveDown", Groupe::APied),
    bouton("MoveLeft", Groupe::APied),
    bouton("MoveRight", Groupe::APied),
    bouton("A", Groupe::APied),
    bouton("Sprint", Groupe::APied),
    bouton("X", Groupe::APied),
    bouton("LS", Groupe::APied),
    bouton("RT", Groupe::APied),
    bouton("LT", Groupe::APied),
    bouton("B", Groupe::APied),
    bouton("LB", Groupe::APied),
    bouton("RB", Groupe::APied),
    bouton("Y", Groupe::APied),
    action("Focus", Groupe::APied, Nature::Plusieurs, Portee::Manette, "CapsLock"),
    avec_alias(
        action("QuickThrow", Groupe::APied, Nature::Une, Portee::Native(PIED), "G"),
        &["quick_throw"],
    ),
    avec_alias(
        action(
            "SwitchShoulder",
            Groupe::APied,
            Nature::Une,
            Portee::Prioritaire(PIED),
            "X",
        ),
        &["switch_shoulder"],
    ),
    avec_alias(
        action("Dive", Groupe::APied, Nature::Une, Portee::Native(NAGE), "Ctrl"),
        &["dive"],
    ),
    // Véhicule.
    action(
        "Handbrake",
        Groupe::Vehicule,
        Nature::Une,
        Portee::Prioritaire(VEHICULE),
        "Space",
    ),
    avec_alias(
        action(
            "Headlights",
            Groupe::Vehicule,
            Nature::Une,
            Portee::Native(VEHICULE),
            "H",
        ),
        &["headlights"],
    ),
    avec_alias(
        action(
            "VehicleAim",
            Groupe::Vehicule,
            Nature::Une,
            Portee::Native(VEHICULE),
            "Mouse2",
        ),
        &["vehicle_aim"],
    ),
    // Avion.
    avec_alias(
        action(
            "AircraftYawLeft",
            Groupe::Avion,
            Nature::Une,
            Portee::Prioritaire(AVION),
            "Q",
        ),
        &["aircraft_yaw_left", "YawLeft"],
    ),
    avec_alias(
        action(
            "AircraftYawRight",
            Groupe::Avion,
            Nature::Une,
            Portee::Prioritaire(AVION),
            "E",
        ),
        &["aircraft_yaw_right", "YawRight"],
    ),
    // Caméra.
    bouton("RS", Groupe::Camera),
    bouton("View", Groupe::Camera),
    avec_alias(
        action("RightStickMouse", Groupe::Camera, Nature::Une, Portee::Manette, "Alt"),
        &["right_stick_mouse"],
    ),
    bouton("LookUp", Groupe::Camera),
    bouton("LookDown", Groupe::Camera),
    bouton("LookLeft", Groupe::Camera),
    bouton("LookRight", Groupe::Camera),
    // Menus.
    bouton("Menu", Groupe::Menus),
    bouton("DpadUp", Groupe::Menus),
    bouton("DpadDown", Groupe::Menus),
    bouton("DpadLeft", Groupe::Menus),
    bouton("DpadRight", Groupe::Menus),
];

const INTERRUPTEUR: Genre = Genre::Interrupteur;

/// Les réglages connus, dans l'ordre de la page Touches.
pub const REGLAGES: &[Reglage] = &[
    Reglage {
        cle: "SprintMode",
        alias: &[],
        groupe: Groupe::APied,
        genre: Genre::Choix {
            valeurs: &["tap", "holda", "click", "hold"],
            alias: &[("tapa", "tap"), ("holdls", "hold")],
        },
        si_absent: "tap",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "NativeActions",
        alias: &["native_actions"],
        groupe: Groupe::APied,
        genre: INTERRUPTEUR,
        si_absent: "1",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "KeyboardDriving",
        alias: &["keyboard_driving"],
        groupe: Groupe::Vehicule,
        genre: INTERRUPTEUR,
        si_absent: "1",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "VehicleAutoCenter",
        alias: &["vehicle_auto_center"],
        groupe: Groupe::Vehicule,
        genre: Genre::Choix {
            valeurs: &["off", "auto", "on"],
            alias: &[
                ("0", "off"),
                ("false", "off"),
                ("no", "off"),
                ("never", "off"),
                ("delay", "auto"),
                ("pc", "auto"),
                ("1", "on"),
                ("true", "on"),
                ("yes", "on"),
                ("stock", "on"),
            ],
        },
        si_absent: "auto",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "Prompts",
        alias: &[],
        groupe: Groupe::Menus,
        genre: Genre::Choix {
            valeurs: &["auto", "keys", "xbox", "playstation"],
            alias: &[
                ("keycaps", "keys"),
                ("keyboard", "keys"),
                ("kb", "keys"),
                ("ps", "playstation"),
                ("dualsense", "playstation"),
            ],
        },
        si_absent: "auto",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "MenuMouse",
        alias: &[],
        groupe: Groupe::Menus,
        genre: INTERRUPTEUR,
        si_absent: "1",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "Enabled",
        alias: &[],
        groupe: Groupe::Souris,
        genre: INTERRUPTEUR,
        si_absent: "1",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "Sensitivity",
        alias: &[],
        groupe: Groupe::Souris,
        genre: Genre::Nombre {
            min: 0.02,
            max: 0.5,
            pas: 0.005,
            decimales: 3,
            curseur: (0.02, 0.5),
        },
        si_absent: "0.045",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "NativeAim",
        alias: &[],
        groupe: Groupe::Souris,
        genre: INTERRUPTEUR,
        si_absent: "1",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "AimSensitivity",
        alias: &["MouseSensitivity"],
        groupe: Groupe::Souris,
        genre: Genre::Nombre {
            min: 0.00005,
            max: 0.05,
            pas: 0.0001,
            decimales: 5,
            curseur: (0.0004, 0.006),
        },
        si_absent: "0.0015",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "InvertY",
        alias: &[],
        groupe: Groupe::Souris,
        genre: INTERRUPTEUR,
        si_absent: "0",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "WheelWeaponSwitch",
        alias: &["wheel_weapon_switch"],
        groupe: Groupe::Souris,
        genre: INTERRUPTEUR,
        si_absent: "1",
        invalide_ignoree: false,
    },
    Reglage {
        cle: "ScrollScopeZoom",
        alias: &["scroll_scope_zoom"],
        groupe: Groupe::Souris,
        genre: INTERRUPTEUR,
        si_absent: "0",
        invalide_ignoree: true,
    },
    // Lecture des lettres du fichier (`gameinput\layout.rs`) : montrée par la page en tête, avec la disposition du
    // clavier, et non dans un groupe ; `LARP_KEYBOARD_LAYOUT` l'emporte sur elle.
    Reglage {
        cle: "KeyboardLayout",
        alias: &["keyboard_layout"],
        groupe: Groupe::Menus,
        genre: Genre::Choix {
            valeurs: &["auto", "physical", "azerty", "qwertz"],
            alias: &[
                ("printed", "auto"),
                ("qwerty", "auto"),
                ("us", "auto"),
                ("vk", "auto"),
                ("virtual", "auto"),
                ("0", "auto"),
                ("off", "auto"),
                ("scancode", "physical"),
                ("scancodes", "physical"),
                ("position", "physical"),
                ("positions", "physical"),
                ("fr", "azerty"),
                ("french", "azerty"),
                ("be", "azerty"),
                ("de", "qwertz"),
                ("german", "qwertz"),
            ],
        },
        si_absent: "auto",
        invalide_ignoree: true,
    },
];

/// Action de ce nom ou de cet alias, casse ignorée.
pub fn action_nommee(nom: &str) -> Option<&'static Action> {
    let nom = nom.trim();
    ACTIONS
        .iter()
        .find(|action| action.cle.eq_ignore_ascii_case(nom) || action.alias.iter().any(|a| a.eq_ignore_ascii_case(nom)))
}

/// Réglage de ce nom ou de cet alias, casse ignorée.
pub fn reglage_nomme(nom: &str) -> Option<&'static Reglage> {
    let nom = nom.trim();
    REGLAGES.iter().find(|reglage| {
        reglage.cle.eq_ignore_ascii_case(nom) || reglage.alias.iter().any(|a| a.eq_ignore_ascii_case(nom))
    })
}

/// Segment de clé de texte d'un nom de `bindings.ini` : `MoveUp` donne `move_up`, `DpadUp` `dpad_up`, `LB` `lb`.
pub fn segment_de_texte(cle: &str) -> String {
    let mut segment = String::with_capacity(cle.len() + 4);
    let octets = cle.as_bytes();
    for (i, &octet) in octets.iter().enumerate() {
        let precedent_minuscule = i > 0 && octets[i - 1].is_ascii_lowercase();
        if octet.is_ascii_uppercase() && precedent_minuscule {
            segment.push('_');
        }
        segment.push(octet.to_ascii_lowercase() as char);
    }
    segment
}

/// Fichier `bindings.ini` que la couche écrit quand elle n'en trouve aucun (`DEFAULT_BINDINGS_INI`), tel quel.
pub const FICHIER_DE_LA_COUCHE: &str = "\
# Edit while the game is closed, or live via F10 -> Controls.
# Live hotkeys: F5 = on-foot mode, F6 = cursor lock, F8 = auto-center, [/] = AimSensitivity
Sensitivity = 0.135
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
MenuMouse = 1
Prompts = auto
KeyboardLayout = auto
KeyboardDriving = 1
VehicleAutoCenter = auto
NativeActions = 1
WheelWeaponSwitch = 1
ScrollScopeZoom = 0
Headlights = H
QuickThrow = G
SwitchShoulder = X
Dive = Ctrl
VehicleAim = Mouse2
Handbrake = Space
AircraftYawLeft = Q
AircraftYawRight = E
Focus = CapsLock, Mouse4
RightStickMouse = Alt
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
Sprint = none
SprintMode = tap
RT = Mouse1
LT = Mouse2
A = Shift, Enter
B = R, Backspace
X = Space, X
Y = F
LB = Tab
RB = Q, Mouse5
LS = Ctrl
RS = C, Mouse3
Menu = Esc
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = E, Right
LookUp = I
LookDown = K
LookLeft = J
LookRight = L
";

// ---------------------------------------------------------------------------------------------------------------
// Dispositions du clavier
// ---------------------------------------------------------------------------------------------------------------

/// Disposition du clavier, pour adapter les lettres d'un fichier pensé pour le QWERTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    Qwerty,
    /// Clavier français : A et Q, W et Z échangés par rapport au QWERTY.
    Azerty,
    /// Clavier allemand : Y et Z échangés.
    Qwertz,
}

impl Disposition {
    /// Identifiant (`qwerty`, `azerty`, `qwertz`).
    pub fn identifiant(self) -> &'static str {
        match self {
            Disposition::Qwerty => "qwerty",
            Disposition::Azerty => "azerty",
            Disposition::Qwertz => "qwertz",
        }
    }

    /// Disposition d'un identifiant, casse ignorée.
    pub fn depuis(identifiant: &str) -> Option<Self> {
        [Disposition::Qwerty, Disposition::Azerty, Disposition::Qwertz]
            .into_iter()
            .find(|d| d.identifiant().eq_ignore_ascii_case(identifiant.trim()))
    }

    /// Lettre qui occupe, dans cette disposition, la place de la lettre `qwerty` d'un clavier QWERTY. Seules les
    /// lettres qui restent des lettres changent ; le M de l'AZERTY, à la place du point-virgule, n'est pas déplacé.
    pub fn lettre_a_la_place_de(self, qwerty: u8) -> u8 {
        let echanges: &[(u8, u8)] = match self {
            Disposition::Qwerty => &[],
            Disposition::Azerty => &[(b'A', b'Q'), (b'Q', b'A'), (b'W', b'Z'), (b'Z', b'W')],
            Disposition::Qwertz => &[(b'Y', b'Z'), (b'Z', b'Y')],
        };
        echanges
            .iter()
            .find(|(de, _)| *de == qwerty)
            .map_or(qwerty, |(_, vers)| *vers)
    }
}
