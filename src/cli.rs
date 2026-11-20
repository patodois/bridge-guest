use std::path::PathBuf;

use clap::{Parser, ValueEnum};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ProviderName {
    /// War Thunder (the game folder)
    Wt,
    /// Warframe (the Cache.Windows folder)
    Wf,
    /// Hytale (Assets.zip; without --game, the launcher's install)
    Hytale,
    /// Shin Megami Tensei III Nocturne HD (the folder that holds smt3hd_Data)
    Nocturne,
    /// Minecraft: Java Edition (a client jar; without --game, the newest one a launcher installed)
    Mc,
    /// Two flat planes with exact geometry, for measuring depth (no game needed)
    #[value(hide = true)]
    Selftest,
}

#[derive(Parser, Debug, Clone)]
#[command(
    version,
    about = "Puts a rewrite-bridge provider's model into a game that hosts the passthrough link",
    long_about = "Connects to a host game as the guest of the passthrough link (rewrite-bridge, \
docs/CONTRACT.md), spawns one model from a provider, and for every camera the host sends renders \
the model on the GPU with exactly that camera and answers with colour and linear depth, so the host \
can put it in its world and hide it behind its own geometry."
)]
pub struct Opts {
    /// Which game's assets to draw from
    #[arg(long, value_enum)]
    pub provider: ProviderName,

    /// The game's files (see --provider). Hytale and Minecraft may leave it out
    #[arg(long)]
    pub game: Option<PathBuf>,

    /// Asset id, as the provider lists it (see --list)
    #[arg(long, required_unless_present = "list")]
    pub id: Option<String>,

    /// Print the ids that contain this text (all with "") and exit
    #[arg(long, value_name = "FILTER")]
    pub list: Option<String>,

    /// Print the clip names of --id and exit
    #[arg(long)]
    pub list_clips: bool,

    /// Animation clip to loop (the model stands in its rest pose without one)
    #[arg(long)]
    pub clip: Option<String>,

    /// The host's control port
    #[arg(long, default_value_t = 47800)]
    pub port: u16,

    /// Read the port and the token from the host's endpoint file (revision 6 of the contract, section 6.2),
    /// before every connection attempt, so a restarted host is found. Use it with a host that requires a
    /// token and writes this file. Instead of --port and --token-file
    #[arg(long, value_name = "FILE", conflicts_with_all = ["port", "token_file"])]
    pub endpoint_file: Option<PathBuf>,

    /// Send the token in this file (its first line) with --port, for a host whose token is fixed rather
    /// than generated. The token is never printed
    #[arg(long, value_name = "FILE")]
    pub token_file: Option<PathBuf>,

    /// Largest image to render and send, WxH; the host's aspect ratio is kept inside it
    #[arg(long, default_value = "640x360", value_parser = parse_size)]
    pub size: (u32, u32),

    /// Stand ahead of the first camera, on the host's ground, facing it, instead of at the origin
    #[arg(long)]
    pub in_front: bool,

    /// Metres from the camera with --in-front (default: 4, or more for a big model)
    #[arg(long, value_parser = parse_positive)]
    pub distance: Option<f32>,

    /// Which way the model faces, degrees about +Y (0 = its front toward +Z). With --in-front the
    /// default is to face the camera
    #[arg(long, value_parser = parse_finite, allow_hyphen_values = true)]
    pub yaw: Option<f32>,

    /// Size of the model relative to the provider's metres
    #[arg(long, default_value_t = 1.0, value_parser = parse_positive)]
    pub scale: f32,

    /// Warframe: largest side of a baked texture, pixels (0 = full size)
    #[arg(long, default_value_t = 1024)]
    pub max_texture: u32,

    /// Also show what is rendered in a window
    #[arg(long)]
    pub window: bool,

    /// Quit after this many seconds
    #[arg(long)]
    pub seconds: Option<f32>,
}

/// A finite number. These values end up in the poses the guest sends, and a sender writes finite
/// numbers (contract section 9.4)
fn parse_finite(s: &str) -> Result<f32, String> {
    let v: f32 = s
        .trim()
        .parse()
        .map_err(|_| format!("{s:?} is not a number"))?;
    if !v.is_finite() {
        return Err("must be a finite number".into());
    }
    Ok(v)
}

/// A finite number above 0: a scale of 0 or below would hide or mirror the model, and a distance of
/// 0 or below would stand it on or behind the camera
fn parse_positive(s: &str) -> Result<f32, String> {
    let v = parse_finite(s)?;
    if v <= 0.0 {
        return Err("must be above 0".into());
    }
    Ok(v)
}

fn parse_size(s: &str) -> Result<(u32, u32), String> {
    let (w, h) = s
        .split_once(['x', 'X'])
        .ok_or("expected WIDTHxHEIGHT, like 640x360")?;
    let w: u32 = w.trim().parse().map_err(|_| "bad width")?;
    let h: u32 = h.trim().parse().map_err(|_| "bad height")?;
    if !(16..=8192).contains(&w) || !(16..=8192).contains(&h) {
        return Err("each side must be 16 to 8192".into());
    }
    Ok((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("640x360"), Ok((640, 360)));
        assert!(parse_size("640").is_err());
        assert!(parse_size("8x8").is_err());
    }

    #[test]
    fn the_documented_command_line_parses() {
        let o = Opts::try_parse_from([
            "bridge-guest",
            "--provider",
            "wf",
            "--game",
            "/g",
            "--id",
            "x",
            "--clip",
            "walk",
            "--port",
            "47801",
            "--size",
            "800x450",
            "--in-front",
            "--scale",
            "2",
        ])
        .unwrap();
        assert_eq!(o.provider, ProviderName::Wf);
        assert_eq!(
            (o.port, o.size, o.in_front, o.scale),
            (47801, (800, 450), true, 2.0)
        );
        assert!(Opts::try_parse_from(["bridge-guest", "--provider", "wt"]).is_err());
        assert!(Opts::try_parse_from(["bridge-guest", "--provider", "wt", "--list", ""]).is_ok());
    }

    #[test]
    fn placement_numbers_must_be_finite_and_scale_and_distance_positive() {
        let base = ["bridge-guest", "--provider", "selftest", "--id", "x"];
        let with = |extra: &[&str]| Opts::try_parse_from(base.iter().chain(extra));
        for bad in [
            &["--scale", "-1"][..],
            &["--scale", "0"],
            &["--scale", "inf"],
            &["--scale", "NaN"],
            &["--distance", "inf"],
            &["--distance", "0"],
            &["--distance", "-3"],
            &["--distance", "nan"],
            &["--yaw", "nan"],
            &["--yaw", "inf"],
            &["--yaw", "-inf"],
        ] {
            assert!(with(bad).is_err(), "{bad:?} was accepted");
        }
        let o = with(&["--scale", "0.5", "--distance", "6", "--yaw", "-90"]).unwrap();
        assert_eq!((o.scale, o.distance, o.yaw), (0.5, Some(6.0), Some(-90.0)));
    }

    #[test]
    fn the_token_options_parse_and_the_endpoint_file_replaces_the_port() {
        let base = ["bridge-guest", "--provider", "selftest", "--id", "x"];
        let with = |extra: &[&str]| Opts::try_parse_from(base.iter().chain(extra));
        let o = with(&["--endpoint-file", "/e.json"]).unwrap();
        assert_eq!(
            o.endpoint_file.as_deref(),
            Some(std::path::Path::new("/e.json"))
        );
        let o = with(&["--port", "47801", "--token-file", "/t"]).unwrap();
        assert_eq!((o.port, o.token_file.is_some()), (47801, true));
        assert!(with(&["--endpoint-file", "/e", "--port", "47801"]).is_err());
        assert!(with(&["--endpoint-file", "/e", "--token-file", "/t"]).is_err());
        assert!(Opts::try_parse_from(["bridge-guest", "--provider", "wt", "--list", ""]).is_ok());
    }
}
