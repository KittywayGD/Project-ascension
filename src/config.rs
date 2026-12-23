//! Options de lancement : `cargo dev -- --seed 42 --demo --screenshot shots/vue.png`.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::showcase::Supply;
use crate::world::generation::{ISLAND_SIZE_M, WORLD_SIZES_M, WorldSeed};
use crate::world::noise::SplitMix64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOptions {
    /// Seed demandée ; `None` = seed aléatoire.
    pub seed: Option<WorldSeed>,
    /// Côté de la carte d'un nouveau monde : 8192 m, ou 512 m pour des essais rapides.
    pub size_m: u32,
    /// Construire la scène de démonstration au démarrage.
    pub demo: bool,
    /// Construire l'usine vitrine (tous les objets) au démarrage : `--showcase` (lignes
    /// jusqu'aux gisements lointains) ou `--showcase=chests` (coffres pleins).
    pub showcase: Option<Supply>,
    /// Nom du monde lancé en ligne de commande : il obtient un emplacement de sauvegarde
    /// (sauvegarde automatique et en quittant). Sans nom, la partie n'est pas sauvegardée.
    pub name: Option<String>,
    /// Emplacement à charger directement, sans passer par l'écran titre.
    pub load: Option<String>,
    /// Outil de développement : prendre quelques captures fixes puis quitter.
    pub screenshot: Option<PathBuf>,
    /// Avec `--screenshot` : tenir chaque vue plus longtemps pour mesurer les FPS.
    pub bench: bool,
    /// Outil de développement : capture de l'écran titre puis fermeture.
    pub title_screenshot: Option<PathBuf>,
    /// Taille (logique) de la fenêtre au lancement : `--window 1280x720`.
    pub window: Option<(u32, u32)>,
    /// Avec `--screenshot` : ne prendre que ces vues (`--views pause,options`).
    pub views: Vec<String>,
}

pub const USAGE: &str = "Usage : cargo dev -- [--seed <entier>] [--size <512|8192>] [--demo] \
[--showcase[=chests]] \
[--name <nom>] [--load <emplacement>] [--screenshot <fichier.png> [--bench] [--views a,b]] \
[--title-screenshot <fichier.png>] [--window <largeur>x<hauteur>]";

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            seed: None,
            size_m: ISLAND_SIZE_M,
            demo: false,
            showcase: None,
            name: None,
            load: None,
            screenshot: None,
            bench: false,
            title_screenshot: None,
            window: None,
            views: Vec::new(),
        }
    }
}

impl LaunchOptions {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            // `--seed=42` équivaut à `--seed 42`.
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) if flag.starts_with("--") => {
                    (flag.to_string(), Some(value.to_string()))
                }
                _ => (arg.clone(), None),
            };
            let mut value = |example: &str| {
                inline.clone().or_else(|| args.next()).ok_or(format!(
                    "{flag} attend une valeur, par exemple {flag} {example}"
                ))
            };
            match flag.as_str() {
                "--demo" => options.demo = true,
                "--showcase" => {
                    options.showcase = Some(match inline.as_deref() {
                        None | Some("lines") => Supply::Lines,
                        Some("chests") => Supply::Chests,
                        Some(other) => {
                            return Err(format!(
                                "--showcase : « {other} » inconnu (lines ou chests)"
                            ));
                        }
                    });
                }
                "--bench" => options.bench = true,
                "--seed" => {
                    let value = value("42")?;
                    let parsed = value.parse::<u64>().map_err(|_| {
                        format!("seed invalide : « {value} » (entier positif attendu)")
                    })?;
                    options.seed = Some(WorldSeed(parsed));
                }
                "--size" => {
                    let value = value("512")?;
                    options.size_m = value
                        .parse::<u32>()
                        .ok()
                        .filter(|size| WORLD_SIZES_M.contains(size))
                        .ok_or(format!("taille invalide : « {value} » (512 ou 8192)"))?;
                }
                "--name" => options.name = Some(value("\"Mon île\"")?),
                "--load" => options.load = Some(value("mon-ile")?),
                "--screenshot" => options.screenshot = Some(PathBuf::from(value("vue.png")?)),
                "--title-screenshot" => {
                    options.title_screenshot = Some(PathBuf::from(value("titre.png")?));
                }
                "--window" => {
                    let value = value("1280x720")?;
                    options.window = value
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                        .filter(|&(w, h): &(u32, u32)| {
                            (320..=8192).contains(&w) && (240..=8192).contains(&h)
                        })
                        .map(Some)
                        .ok_or(format!(
                            "taille de fenêtre invalide : « {value} » (ex. 1280x720)"
                        ))?;
                }
                "--views" => {
                    options.views = value("pause,options")?
                        .split(',')
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(String::from)
                        .collect();
                }
                _ => return Err(format!("option inconnue : {arg}")),
            }
        }
        if options.load.is_some()
            && (options.seed.is_some()
                || options.demo
                || options.showcase.is_some()
                || options.size_m != ISLAND_SIZE_M)
        {
            return Err(
                "--load reprend un monde existant : pas de --seed, de --size, de --demo ni de --showcase"
                    .into(),
            );
        }
        if options.demo && options.showcase.is_some() {
            return Err(
                "--demo et --showcase construisent deux usines : choisir l'une des deux".into(),
            );
        }
        if !options.views.is_empty() && options.screenshot.is_none() {
            return Err(
                "--views choisit des vues de --screenshot : ajouter --screenshot vue.png".into(),
            );
        }
        if options.bench && options.screenshot.is_none() {
            return Err(
                "--bench mesure les vues de --screenshot : ajouter --screenshot vue.png".into(),
            );
        }
        Ok(options)
    }

    /// Une option demande de jouer tout de suite (sans passer par l'écran titre).
    pub fn skips_title(&self) -> bool {
        self.seed.is_some()
            || self.demo
            || self.showcase.is_some()
            || self.name.is_some()
            || self.load.is_some()
            || self.screenshot.is_some()
            || self.size_m != ISLAND_SIZE_M
    }

    /// La seed demandée, ou une seed aléatoire tirée de l'horloge.
    pub fn seed_or_random(&self) -> WorldSeed {
        self.seed.unwrap_or_else(random_seed)
    }
}

pub fn random_seed() -> WorldSeed {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    // Mélange pour que deux lancements rapprochés donnent des seeds très différentes.
    let mut rng = SplitMix64::new(nanos ^ u64::from(std::process::id()));
    // Seeds limitées à 9 chiffres : faciles à noter et à retaper.
    WorldSeed(rng.next_u64() % 1_000_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<LaunchOptions, String> {
        LaunchOptions::parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_arguments_means_random_seed() {
        assert_eq!(parse(&[]), Ok(LaunchOptions::default()));
    }

    #[test]
    fn demo_flag_combines_with_the_seed() {
        assert_eq!(
            parse(&["--demo", "--seed", "7"]),
            Ok(LaunchOptions {
                seed: Some(WorldSeed(7)),
                demo: true,
                ..LaunchOptions::default()
            })
        );
    }

    #[test]
    fn accepts_both_seed_syntaxes() {
        let expected = Ok(LaunchOptions {
            seed: Some(WorldSeed(42)),
            ..LaunchOptions::default()
        });
        assert_eq!(parse(&["--seed", "42"]), expected);
        assert_eq!(parse(&["--seed=42"]), expected);
    }

    #[test]
    fn rejects_invalid_input() {
        assert!(parse(&["--seed"]).is_err());
        assert!(parse(&["--seed", "abc"]).is_err());
        assert!(parse(&["--seed", "-3"]).is_err());
        assert!(parse(&["--plop"]).is_err());
        assert!(parse(&["--screenshot"]).is_err());
    }

    #[test]
    fn name_and_load_options() {
        let options = parse(&["--name", "Île test", "--seed=3"]).unwrap();
        assert_eq!(options.name.as_deref(), Some("Île test"));
        assert!(options.skips_title());
        assert_eq!(
            parse(&["--load", "ile"]).unwrap().load.as_deref(),
            Some("ile")
        );
        assert!(parse(&["--load", "ile", "--demo"]).is_err());
        assert!(!parse(&[]).unwrap().skips_title());
    }

    #[test]
    fn size_defaults_to_the_island_and_accepts_the_small_map() {
        assert_eq!(parse(&[]).unwrap().size_m, ISLAND_SIZE_M);
        assert_eq!(parse(&["--size", "512"]).unwrap().size_m, 512);
        assert!(parse(&["--size", "1000"]).is_err());
        assert!(parse(&["--load", "ile", "--size=512"]).is_err());
    }

    #[test]
    fn window_size_and_views() {
        let options = parse(&[
            "--screenshot",
            "vue.png",
            "--views",
            "pause, machine",
            "--window=1280x720",
        ])
        .unwrap();
        assert_eq!(options.window, Some((1280, 720)));
        assert_eq!(options.views, ["pause", "machine"]);
        assert!(parse(&["--window", "grand"]).is_err());
        assert!(parse(&["--window", "10x10"]).is_err());
        assert!(parse(&["--views", "pause"]).is_err());
    }

    #[test]
    fn bench_needs_screenshot() {
        assert!(parse(&["--bench"]).is_err());
        let options = parse(&["--screenshot", "vue.png", "--bench"]).unwrap();
        assert!(options.bench);
    }

    #[test]
    fn showcase_chooses_its_supply() {
        assert_eq!(
            parse(&["--showcase"]).unwrap().showcase,
            Some(Supply::Lines)
        );
        assert_eq!(
            parse(&["--showcase=chests"]).unwrap().showcase,
            Some(Supply::Chests)
        );
        assert!(parse(&["--showcase"]).unwrap().skips_title());
        assert!(parse(&["--showcase=plop"]).is_err());
        assert!(parse(&["--showcase", "--demo"]).is_err());
        assert!(parse(&["--load", "ile", "--showcase"]).is_err());
    }

    #[test]
    fn screenshot_takes_a_path() {
        let options = parse(&["--screenshot", "out/vue.png", "--demo"]).unwrap();
        assert_eq!(options.screenshot, Some(PathBuf::from("out/vue.png")));
        assert!(options.demo);
    }
}
