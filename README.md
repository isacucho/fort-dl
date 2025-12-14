# fort-dl

download and extract content from epic's fortnite cdn

## usage

```bash
# list available tags
cargo run -- --manifest-id 5LGbv0AbMECF7SogsEGAksdyakPVLg --list-tags

# download specific tags
cargo run -- --manifest-id <id> -t FrontEnd -t Startup

# download by layer
cargo run -- --manifest-id <id> --layer base-game --layer festival

# download base game
cargo run -- --manifest-id <id> --base-game

# download everything
cargo run -- --manifest-id <id> --all

# scan existing installation
cargo run -- --scan --output ./output

# verify files
cargo run -- --manifest-id <id> --scan --verify
```

## options

### required
- `--manifest-id` - manifest id (required for downloads and verification)
    - find this in `<Path To Installation (inside the APK/App on mobile)>/Cloud/cloudcontent.json`

### content selection
- `-t, --tag` - content tags to download (can specify multiple)
- `--layer` - download by layer (base-game, festival, creative, etc.)
- `--base-game` - download base game tags
- `--all` - download all available tags
- `--list-tags` - list available tags and exit

### directories
- `-o, --output` - output directory (should be PersistentDownloadDir, default: `output`)
  - files are extracted to `output/InstalledBundles/`
  - on iOS, this should be `<container>/Data/Documents/FortniteGame/PersistentDownloadDir`
  - on Android, this should be `/storage/emulated/0/Android/data/com.epicgames.fortnite/files`
- `-c, --cache` - custom cache directory for downloaded chunks
  - default: OS temp directory (`/tmp/fort-dl-cache` on unix, `%TEMP%/fort-dl-cache` on windows)
  - cache is automatically cleaned up after extraction unless `--keep-cache` is specified
- `--keep-cache` - preserve cache directory after completion
  - useful for running multiple downloads or incremental updates
  - cache directory location will be printed on completion

### download/extraction behavior
- `--download-only` - only download chunks, don't extract files
  - **requires** `--keep-cache` to be useful
  - cache directory location will be preserved and printed
- `--force-redownload` - force re-download of cached chunkdb files
- `--force-extract` - force re-extraction of all files (ignore existing)
- `--concurrency` - number of concurrent downloads (default: 64)

### scanning and verification
- `--scan` - scan existing installation and show what's installed
- `--verify` - verify file hashes against manifest (works with `--scan` or during install)
  - corrupted files are detected and re-extracted

### misc
- `-q, --quiet` - quiet mode (less output)

## examples

```bash
# download base game to custom output
cargo run -- --manifest-id 5LGbv0AbMECF7SogsEGAksdyakPVLg --base-game -o ./Path/To/FortniteGame

# download specific tags with custom cache location
cargo run -- --manifest-id <id> -t FrontEnd -c ./my-cache --keep-cache

# download only (no extraction) - useful for pre-downloading
cargo run -- --manifest-id <id> --base-game --download-only --keep-cache

# use existing cache to extract different tags
cargo run -- --manifest-id <id> -t Festival -c ./my-cache --keep-cache

# scan and verify installation
cargo run -- --manifest-id <id> --scan --verify --output ./output

# incremental update (only downloads/extracts what's missing)
cargo run -- --manifest-id <id> --layer base-game --layer festival -o ./Path/To/FortniteGame
```

## cache behavior

- by default, chunks are cached in the OS temp directory (`/tmp/fort-dl-cache`)
- cache is automatically deleted after extraction completes (unless `--keep-cache` is specified)
- you can specify a custom cache location with `-c/--cache`
- cached files are validated (size and magic number) - corrupted caches are automatically re-downloaded
- use `--keep-cache` to preserve the cache for:
  - running multiple extractions from the same chunks
  - incremental updates
  - debugging