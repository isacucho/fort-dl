/// Epic Games CDN base URL
pub const BASE_URL: &str = "https://download.epicgames.com/Builds/Fortnite/Content/CloudDir";

/// Map layer names to their corresponding chunk group tags
pub fn get_layer_tags(layer: &str) -> Option<&'static [&'static str]> {
    match layer.to_lowercase().as_str() {
        "base-game" => Some(&[
            "Startup",
            "StartupOptional",
            "FrontEndOptional",
            "DefaultGameplayChunkOptional",
            "FNOne",
            "FNOneOptional",
            "Encrypted",
            "EncryptedOptional",
            "CosmeticPreInstall",
            "CosmeticPreInstallOptional",
        ]),
        "battle-royale" => Some(&[
            "FortniteBR",
            "FortniteBROptional",
            "FortniteBROnDemand",
            "GFP_BRRoot",
            "GFP_BRRootOptional",
            "GFP_BRCosmetics",
            "GFP_BRCosmeticsOptional",
            "GFP_BRCosmeticsInstallOnDemand",
            "GFP_BRCosmeticsInstallOnDemandFat",
            "GFP_BRCosmeticsInstallOnDemandFat_EnableIAD",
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
            "GFP_JunoRootOptional",
        ]),
        "festival" => Some(&[
            "GFP_Sparks",
            "GFP_SparksOptional",
        ]),
        "blitz" => Some(&[
            "GFP_BlitzRoot",
            "GFP_BlitzRootOptional",
        ]),
        "stride-mice" => Some(&[
            "GFP_StrideMiceRoot",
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
        ("battle-royale", get_layer_tags("battle-royale").unwrap_or(&[])),
        ("creative", get_layer_tags("creative").unwrap_or(&[])),
        ("save-the-world", get_layer_tags("save-the-world").unwrap_or(&[])),
        ("rocket-racing", get_layer_tags("rocket-racing").unwrap_or(&[])),
        ("lego", get_layer_tags("lego").unwrap_or(&[])),
        ("festival", get_layer_tags("festival").unwrap_or(&[])),
        ("blitz", get_layer_tags("blitz").unwrap_or(&[])),
        ("stride-mice", get_layer_tags("stride-mice").unwrap_or(&[])),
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
        "battle-royale",
        "creative",
        "save-the-world",
        "rocket-racing",
        "lego",
        "festival",
        "blitz",
        "stride-mice",
    ]
}

