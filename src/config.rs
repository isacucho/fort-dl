/// Epic Games CDN base URL
pub const BASE_URL: &str = "https://download.epicgames.com/Builds/Fortnite/Content/CloudDir";

/// Map layer names to their corresponding chunk group tags
pub fn get_layer_tags(layer: &str) -> Option<&'static [&'static str]> {
    match layer.to_lowercase().as_str() {
        "base-game" => Some(&[
            "Startup",
			"FNOne",
			"Encrypted",
			"CosmeticPreInstall",
			"GFP_BlitzRoot",
			"GFP_BRCosmeticsInstallOnDemand",
            "GFP_BRCosmeticsInstallOnDemandFat_EnableIAD",
            "Lang.es-ES",
            "Lang.zh-CN",
            "Lang.es-419",
            "Lang.it",
            "StartupOptional",
            "FrontEndOptional",
            "DefaultGameplayChunkOptional",
            "FNOneOptional",
            "EncryptedOptional",
            "CosmeticPreInstallOptional",
            "Lang.deOptional",
            "Lang.es-419Optional",
            "Lang.es-ESOptional",
            "Lang.frOptional",
            "Lang.itOptional",
            "Lang.plOptional",
            "Lang.zh-CNOptional",
            "Lang.ruOptional",
        ]),
          "cosmetics" => Some(&[
            "GFP_BRCosmetics",
        ]),
        "battle-royale" => Some(&[
            "FortniteBR",
            "GFP_BRRoot",
        ]),
        "creative" => Some(&[
            "GFP_CreativeRoot",
            "GFP_CreativeRootOptional",
        ]),
        "save-the-world" => Some(&[
            "GFP_SaveTheWorldRoot",
            "GFP_SaveTheWorldRootOptional",
        ]),
        "rocket-racing" => Some(&[
            "GFP_DelMarRoot",
            "GFP_DelMarRootOptional",

        ]),
        "lego" => Some(&[
            "GFP_JunoRoot",
        ]),
        "festival" => Some(&[
            "GFP_Sparks",
			"GFP_SparksOptional",

        ]),
        "optional/hd-textures" => Some(&[
        	"FortniteBROnDemandOptional",
        	"GFP_BRCosmeticsInstallOnDemandFat_DisableIAD",
        	"GFP_BaseInstallRootOptional",
            "GFP_BlitzRootOptional",
            "GFP_JunoRootOptional",
            "GFP_BRRootOptional",
            "GFP_BRCosmeticsOptional",
            "GFP_BRCosmeticsInstallOnDemandFat",
            "FortniteBROptional",
            "FortniteBROnDemand",
            "StartupOptional",
            "FrontEndOptional",
            "DefaultGameplayChunkOptional",
            "FNOneOptional",
            "EncryptedOptional",
            "CosmeticPreInstallOptional",

        ]),
        "daft-punk" => Some(&[
            "GFP_StrideMiceRoot",
            "GFP_Sparks",
            "GFP_StrideMiceRootOptional",
        ]),
        _ => None,
    }
}

/// Get which layer a tag belongs to (if any)
pub fn get_tag_layer(tag: &str) -> Option<&'static str> {
    // Check each layer's tags
    let layers = [
        ("base-game", get_layer_tags("base-game").unwrap_or(&[])),
        ("cosmetics", get_layer_tags("cosmetics").unwrap_or(&[])),
        ("battle-royale", get_layer_tags("battle-royale").unwrap_or(&[])),
        ("creative", get_layer_tags("creative").unwrap_or(&[])),
        ("save-the-world", get_layer_tags("save-the-world").unwrap_or(&[])),
        ("rocket-racing", get_layer_tags("rocket-racing").unwrap_or(&[])),
        ("lego", get_layer_tags("lego").unwrap_or(&[])),
        ("festival", get_layer_tags("festival").unwrap_or(&[])),
        ("optional/hd-textures", get_layer_tags("optional/hd-textures").unwrap_or(&[])),
        ("daft-punk", get_layer_tags("daft-punk").unwrap_or(&[])),

    ];
    
    for (layer_name, layer_tags) in layers.iter() {
        if layer_tags.contains(&tag) {
            return Some(layer_name);
        }
    }
    
    None
}

/// Get all available layer names
pub fn get_available_layers() -> &'static [&'static str] {
    &[
        "base-game",
        "cosmetics",
        "battle-royale",
        "creative",
        "save-the-world",
        "rocket-racing",
        "lego",
        "festival",
        "optional/hd-textures",
        "daft-punk",
    ]
}

/// Normalize tag names that must share a common on-disk folder.
pub fn canonical_bundle_folder(tag: &str) -> &str {
    match tag {
        "GFP_BRCosmeticsInstallOnDemandFat_EnableIAD"
        | "GFP_BRCosmeticsInstallOnDemandFat_DisableIAD" => "GFP_BRCosmeticsInstallOnDemandFat",
        _ => tag,
    }
}
