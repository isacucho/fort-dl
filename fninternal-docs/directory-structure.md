# Directory Structure

This document describes the directory structure used by Fortnite on Android devices and how this downloader replicates it.

## Android Device Structure

On an Android device, Fortnite stores its data at:
```
/storage/emulated/0/Android/data/com.epicgames.fortnite/files/
```

### Top-Level Directories

```
files/
├── BackgroundHttp/          # Background download management
├── CMS/                     # Content Management System cache
├── ChunkDownload/           # Temporary chunk downloads
├── EMS/                     # Epic Matchmaking Service data
├── InstalledBundles/        # Extracted game content ← Main content
├── IoStore/                 # I/O store cache
├── LMS/                     # Local Manifest Storage
├── ManifestCache/           # Cached manifests
├── StagingBundles/          # Bundles being installed
├── UnrealGame/              # Game runtime data
└── ias/                     # Install Analytics Service
```

### InstalledBundles Structure

This is where extracted game content lives:

```
InstalledBundles/
├── ManifestArchive.journal      # Installation tracking
├── Startup/
│   ├── BuildIdentity.txt
│   └── FortniteGame/
│       └── Content/
│           ├── DefaultTags/
│           │   └── TagPlaceholder_Startup.txt
│           └── Paks/
│               ├── pakchunk0-Android_ASTCClient.pak
│               ├── pakchunk0-Android_ASTCClient.ucas
│               ├── pakchunk0-Android_ASTCClient.utoc
│               ├── pakchunk0ondemand-Android_ASTCClient.pak
│               ├── pakchunk0ondemand-Android_ASTCClient.ucas
│               └── pakchunk0ondemand-Android_ASTCClient.utoc
├── Encrypted/
│   └── FortniteGame/
│       └── Content/
│           ├── DefaultTags/
│           │   └── TagPlaceholder_Encrypted.txt
│           └── Paks/
│               ├── pakchunk1036-Android_ASTCClient.pak
│               ├── pakchunk1036-Android_ASTCClient.ucas
│               └── pakchunk1036-Android_ASTCClient.utoc
├── FrontEnd/
│   └── FortniteGame/
│       └── Content/
│           ├── DefaultTags/
│           │   └── TagPlaceholder_FrontEnd.txt
│           └── Paks/
│               ├── pakchunk20-Android_ASTCClient.pak
│               ├── pakchunk20-Android_ASTCClient.ucas
│               └── pakchunk20-Android_ASTCClient.utoc
├── Lang.de/
│   └── FortniteGame/
│       └── Content/
│           ├── DefaultTags/
│           │   └── TagPlaceholder_Langde.txt
│           └── Paks/
│               ├── pakchunk2-Android_ASTCClient.pak
│               ├── pakchunk2-Android_ASTCClient.ucas
│               └── pakchunk2-Android_ASTCClient.utoc
└── ... (other tags)
```

### Tag Directory Structure

Each tag follows this pattern:

```
{TagName}/
└── FortniteGame/
    └── Content/
        ├── DefaultTags/
        │   └── TagPlaceholder_{TagName}.txt
        └── Paks/
            ├── pakchunk{N}-Android_ASTCClient.pak
            ├── pakchunk{N}-Android_ASTCClient.ucas
            └── pakchunk{N}-Android_ASTCClient.utoc
```

### File Types in Paks/

| Extension | Description |
|-----------|-------------|
| `.pak` | Package file (contains file index) |
| `.ucas` | Unreal Content Archive Store (bulk data) |
| `.utoc` | Unreal Table of Contents |
| `.uondemandtoc` | On-demand content TOC |

### Chunk Numbers

Different chunk numbers correspond to different content types:

| Chunk Range | Content |
|-------------|---------|
| 0 | Startup |
| 2-9 | Languages |
| 10 | DefaultGameplayChunk |
| 20 | FrontEnd |
| 30 | GFP_BaseInstallRoot |
| 32 | CosmeticPreInstall |
| 35 | GFP_BlitzRoot |
| 90 | FNOne |
| 100+ | Various content |
| 1036-1050 | Encrypted |

## Downloader Output Structure

This downloader creates a similar structure:

```
{output}/
├── InstallBundleManagerReportCache.json
└── InstalledBundles/
    ├── ManifestArchive.journal
    ├── {Tag1}/
    │   └── FortniteGame/
    │       └── Content/
    │           ├── DefaultTags/
    │           └── Paks/
    ├── {Tag2}/
    │   └── ...
    └── ...
```

## ManifestArchive.journal

Tracks installed content:

```ini
[ManifestVersion]
Version=1
Branch=++Fortnite+Release-39.10

[Startup]
ManifestName=NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest
NextManifestName=
LastUpdateTime=2025.01.01-12.00.00
LastAccessTime=2025.01.01-12.00.00
LastContentBackgroundDownloadType=InstallBundleSourceBPS:ChunkDBs

[FrontEnd]
ManifestName=NSPC0BUObfR2e9vFG0yw6Q3WG92F3A.manifest
...
```

## InstallBundleManagerReportCache.json

Tracks download state:

```json
{
  "ContextName": "ESP",
  "SessionId": "ABC123...",
  "LoadedCount": 1,
  "SourceReports": [
    {
      "SourceType": "BuildPatchServices",
      "TargetVersion": "++Fortnite+Release-39.10-CL-48976544-Android",
      "Bundles": [
        {
          "Name": "Startup",
          "State": {
            "Type": "StateUpdated",
            "Value": {
              "DownloadedSize": 119013376
            }
          }
        }
      ]
    }
  ]
}
```

## Cache Directory

The downloader uses a cache directory for downloaded ChunkDB files:

```
{cache}/
├── Full.ini
├── {ManifestId}.manifest
├── {ManifestId}_Startup.part1.chunkdb
├── {ManifestId}_Startup.part2.chunkdb
├── {ManifestId}_FrontEnd.part1.chunkdb
└── ...
```

This allows resuming downloads and avoids re-downloading unchanged content.

