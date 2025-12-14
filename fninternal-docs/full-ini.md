# Full.ini Format

`Full.ini` is a configuration file that maps installation tags to their associated ChunkDB files. It's the entry point for determining what to download for each content tag.

## Location

```
https://epicgames-download1.akamaized.net/Builds/Fortnite/Content/CloudDir/{ManifestId}/Full.ini
```

## File Format

The file uses INI-style sections with custom fields:

```ini
[{ManifestId}.manifest,{TagName}]
S3Download="/ChunkDbs/{ManifestId}_{TagName}.part1.chunkdb,{Size}"
S3Download="/ChunkDbs/{ManifestId}_{TagName}.part2.chunkdb,{Size}"
...
```

## Section Header

```
[NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest,FrontEnd]
```

| Part | Description |
|------|-------------|
| `NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest` | Manifest filename |
| `FrontEnd` | Tag name |

## S3Download Entry

```
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_FrontEnd.part1.chunkdb,52283235"
```

| Part | Description |
|------|-------------|
| `/ChunkDbs/...` | CDN path to ChunkDB file |
| `52283235` | File size in bytes |

## Example Full.ini

```ini
[NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest,Startup]
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_Startup.part1.chunkdb,52283235"
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_Startup.part2.chunkdb,51877229"
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_Startup.part3.chunkdb,15359022"

[NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest,FrontEnd]
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_FrontEnd.part1.chunkdb,42000000"
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_FrontEnd.part2.chunkdb,42000000"
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_FrontEnd.part3.chunkdb,42000000"
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_FrontEnd.part4.chunkdb,34700000"

[NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest,Lang.de]
S3Download="/ChunkDbs/NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_Lang.de.chunkdb,3145728"

[NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest,GFP_BRCosmeticsInstallOnDemand]
; Empty tag - no ChunkDB files, just a placeholder
```

## Common Tags

### Base Game Tags
| Tag | Description |
|-----|-------------|
| `Startup` | Core startup files |
| `Encrypted` | Encrypted pak files |
| `CosmeticPreInstall` | Pre-installed cosmetics |
| `FrontEnd` | Menu/UI assets |
| `DefaultGameplayChunk` | Default gameplay |
| `FNOne` | Fortnite One mode |
| `GFP_BaseInstallRoot` | Base installation |
| `GFP_BlitzRoot` | Blitz mode |
| `GFP_BRCosmeticsInstallOnDemand` | On-demand cosmetics |
| `GFP_BRCosmeticsInstallOnDemandFat` | Fat cosmetics package |

### Language Tags
| Tag | Language |
|-----|----------|
| `Lang.de` | German |
| `Lang.fr` | French |
| `Lang.es-ES` | Spanish (Spain) |
| `Lang.es-419` | Spanish (Latin America) |
| `Lang.it` | Italian |
| `Lang.pl` | Polish |
| `Lang.ru` | Russian |
| `Lang.zh-CN` | Chinese (Simplified) |

### Optional Tags
Tags ending in `Optional` contain supplementary content:
- `StartupOptional`
- `FrontEndOptional`
- `Lang.deOptional`

## Parsing

```rust
fn parse_full_ini(content: &str) -> HashMap<String, Vec<ChunkDBInfo>> {
    let mut tags = HashMap::new();
    let mut current_tag = None;
    
    for line in content.lines() {
        let line = line.trim();
        
        // Section header
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(comma) = line.rfind(',') {
                let tag = &line[comma + 1..line.len() - 1];
                current_tag = Some(tag.to_string());
                tags.entry(tag.to_string()).or_default();
            }
        }
        // S3Download entry
        else if line.starts_with("S3Download=") {
            if let Some(ref tag) = current_tag {
                let value = line
                    .trim_start_matches("S3Download=")
                    .trim_matches('"');
                
                if let Some(comma) = value.rfind(',') {
                    let path = &value[..comma];
                    let size: u64 = value[comma + 1..].parse().unwrap_or(0);
                    
                    tags.get_mut(tag).unwrap().push(ChunkDBInfo {
                        path: path.to_string(),
                        size,
                    });
                }
            }
        }
    }
    
    tags
}
```

## Size Calculation

To calculate total download size for a tag:

```rust
fn tag_size(tag: &str, tags: &HashMap<String, Vec<ChunkDBInfo>>) -> u64 {
    tags.get(tag)
        .map(|infos| infos.iter().map(|i| i.size).sum())
        .unwrap_or(0)
}
```

## Cache Validation

Use the size from Full.ini to validate cached ChunkDB files:

```rust
fn is_cache_valid(path: &Path, expected_size: u64) -> bool {
    match fs::metadata(path) {
        Ok(meta) => meta.len() == expected_size,
        Err(_) => false,
    }
}
```

