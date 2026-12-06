use super::*;
use std::io::Cursor;

fn footer_bytes(
    magic: u32,
    version: u32,
    encrypted: u8,
    index_offset: u64,
    index_size: u64,
) -> Vec<u8> {
    let mut footer = Vec::with_capacity(221);
    footer.extend_from_slice(&0u128.to_le_bytes());
    footer.push(encrypted);
    footer.extend_from_slice(&magic.to_le_bytes());
    footer.extend_from_slice(&version.to_le_bytes());
    footer.extend_from_slice(&index_offset.to_le_bytes());
    footer.extend_from_slice(&index_size.to_le_bytes());
    footer.extend_from_slice(&[0u8; 20]);
    footer.extend_from_slice(&[0u8; 160]);
    footer
}

fn pak_with_directory(directory: &[u8]) -> Vec<u8> {
    let mut primary = Vec::new();
    write_fstring(&mut primary, "../../../");
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&0u64.to_le_bytes());
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&1u32.to_le_bytes());
    let dir_offset = primary.len() as u64 + 8 + 8 + 20;
    primary.extend_from_slice(&dir_offset.to_le_bytes());
    primary.extend_from_slice(&(directory.len() as u64).to_le_bytes());
    primary.extend_from_slice(&[0u8; 20]);

    let mut bytes = primary.clone();
    bytes.extend_from_slice(directory);
    bytes.extend_from_slice(&footer_bytes(MAGIC, 11, 0, 0, primary.len() as u64));
    bytes
}

fn write_fstring_utf16(buf: &mut Vec<u8>, s: &str) {
    let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    let len = -(units.len() as i32);
    buf.extend_from_slice(&len.to_le_bytes());
    for u in units {
        buf.extend_from_slice(&u.to_le_bytes());
    }
}

#[test]
fn round_trips_a_simple_pak() {
    let bytes = test_pak(
        "../../../",
        &[
            "Pal/Content/Pal/Blueprint/A.uasset",
            "Pal/Content/Pal/Blueprint/A.uexp",
        ],
    );
    let mut cursor = Cursor::new(bytes);
    let listing = read_pak_listing(&mut cursor).unwrap();
    assert_eq!(listing.version, 11);
    assert_eq!(listing.mount_point, "../../../");
    assert_eq!(
        listing.files,
        vec![
            "Pal/Content/Pal/Blueprint/A.uasset".to_string(),
            "Pal/Content/Pal/Blueprint/A.uexp".to_string(),
        ]
    );
}

#[test]
fn rejects_a_buffer_shorter_than_a_footer() {
    let mut cursor = Cursor::new(vec![0u8; 100]);
    assert_eq!(read_pak_listing(&mut cursor), Err(PakIndexError::NotAPak));
}

#[test]
fn rejects_a_bad_magic() {
    let mut bytes = vec![0u8; 50];
    bytes.extend_from_slice(&footer_bytes(0, 11, 0, 0, 0));
    let mut cursor = Cursor::new(bytes);
    assert_eq!(read_pak_listing(&mut cursor), Err(PakIndexError::NotAPak));
}

#[test]
fn rejects_an_unsupported_version() {
    let mut bytes = vec![0u8; 50];
    bytes.extend_from_slice(&footer_bytes(MAGIC, 12, 0, 0, 0));
    let mut cursor = Cursor::new(bytes);
    assert_eq!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::UnsupportedVersion(12))
    );
}

const ALL_VERSIONS: [(TestPakVersion, u32); 10] = [
    (TestPakVersion::V3, 3),
    (TestPakVersion::V4, 4),
    (TestPakVersion::V5, 5),
    (TestPakVersion::V6, 6),
    (TestPakVersion::V7, 7),
    (TestPakVersion::V8A, 8),
    (TestPakVersion::V8B, 8),
    (TestPakVersion::V9, 9),
    (TestPakVersion::V10, 10),
    (TestPakVersion::V11, 11),
];

#[test]
fn every_supported_version_round_trips() {
    for (version, major) in ALL_VERSIONS {
        let bytes = test_pak_version(
            version,
            "../../../Pal/Content/Mods/X/",
            &["Blueprint/A.uasset", "Blueprint/A.uexp"],
        );
        let listing = read_pak_listing(&mut Cursor::new(bytes))
            .unwrap_or_else(|error| panic!("{version:?}: {error}"));
        assert_eq!(listing.version, major, "{version:?}");
        assert_eq!(
            listing.mount_point, "../../../Pal/Content/Mods/X/",
            "{version:?}"
        );
        assert_eq!(
            listing.files,
            vec![
                "Blueprint/A.uasset".to_string(),
                "Blueprint/A.uexp".to_string()
            ],
            "{version:?}"
        );
    }
}

/// Bytes written by hand in the layout a real v3 Workshop pak uses, so the
/// reader is checked against the format rather than against its own fixture.
#[test]
fn reads_a_hand_written_v3_pak_with_a_compressed_entry() {
    let mut index = Vec::new();
    index.extend_from_slice(&10i32.to_le_bytes());
    index.extend_from_slice(b"../../../\0");
    index.extend_from_slice(&2u32.to_le_bytes());
    for (path, method, blocks) in [("Pal/A.uasset", 1u32, 2u32), ("Pal/A.uexp", 0, 0)] {
        let len = path.len() as i32 + 1;
        index.extend_from_slice(&len.to_le_bytes());
        index.extend_from_slice(path.as_bytes());
        index.push(0);
        index.extend_from_slice(&[0u8; 24]);
        index.extend_from_slice(&method.to_le_bytes());
        index.extend_from_slice(&[0u8; 20]);
        if method != 0 {
            index.extend_from_slice(&blocks.to_le_bytes());
            index.extend_from_slice(&vec![0u8; 16 * blocks as usize]);
        }
        index.push(0);
        index.extend_from_slice(&0x1_0000u32.to_le_bytes());
    }
    let mut bytes = index.clone();
    bytes.extend_from_slice(&MAGIC.to_le_bytes());
    bytes.extend_from_slice(&3u32.to_le_bytes());
    bytes.extend_from_slice(&0u64.to_le_bytes());
    bytes.extend_from_slice(&(index.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&[0u8; 20]);

    let listing = read_pak_listing(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(listing.version, 3);
    assert_eq!(
        listing.files,
        vec!["Pal/A.uasset".to_string(), "Pal/A.uexp".to_string()]
    );
}

#[test]
fn a_v8a_compression_slot_is_one_byte() {
    let bytes = test_legacy_pak(
        TestPakVersion::V8A,
        "../../../",
        &[
            TestEntry {
                path: "Pal/A.uasset",
                blocks: 3,
                flags: 0,
            },
            TestEntry {
                path: "Pal/B.uasset",
                blocks: 0,
                flags: 0,
            },
        ],
    );
    let listing = read_pak_listing(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(
        listing.files,
        vec!["Pal/A.uasset".to_string(), "Pal/B.uasset".to_string()]
    );
}

#[test]
fn a_delete_record_is_skipped_from_v6_and_kept_before() {
    let entries = [
        TestEntry {
            path: "Pal/Gone.uasset",
            blocks: 0,
            flags: DELETED_FLAG,
        },
        TestEntry {
            path: "Pal/Kept.uasset",
            blocks: 0,
            flags: 1,
        },
    ];
    let v6 = read_pak_listing(&mut Cursor::new(test_legacy_pak(
        TestPakVersion::V6,
        "../../../",
        &entries,
    )))
    .unwrap();
    assert_eq!(v6.files, vec!["Pal/Kept.uasset".to_string()]);
    let v5 = read_pak_listing(&mut Cursor::new(test_legacy_pak(
        TestPakVersion::V5,
        "../../../",
        &entries,
    )))
    .unwrap();
    assert_eq!(v5.files.len(), 2);
}

#[test]
fn a_legacy_encrypted_index_is_encrypted() {
    let index = legacy_index(Layout::V4, "../../../", &[]);
    let mut bytes = index.clone();
    bytes.extend_from_slice(&test_footer(Layout::V4, MAGIC, 1, 0, 0, index.len() as u64));
    assert_eq!(
        read_pak_listing(&mut Cursor::new(bytes)),
        Err(PakIndexError::Encrypted)
    );
}

#[test]
fn a_frozen_v9_index_is_unsupported() {
    let index = legacy_index(Layout::V9, "../../../", &[]);
    let mut bytes = index.clone();
    bytes.extend_from_slice(&test_footer(Layout::V9, MAGIC, 0, 1, 0, index.len() as u64));
    assert_eq!(
        read_pak_listing(&mut Cursor::new(bytes)),
        Err(PakIndexError::UnsupportedVersion(9))
    );
}

#[test]
fn a_v2_footer_is_an_unsupported_version() {
    let mut bytes = vec![0u8; 64];
    bytes.extend_from_slice(&MAGIC.to_le_bytes());
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&[0u8; 36]);
    assert_eq!(
        read_pak_listing(&mut Cursor::new(bytes)),
        Err(PakIndexError::UnsupportedVersion(2))
    );
}

#[test]
fn a_legacy_entry_count_over_the_cap_is_malformed() {
    let mut index = Vec::new();
    write_fstring(&mut index, "../../../");
    index.extend_from_slice(&((MAX_FILE_COUNT + 1) as u32).to_le_bytes());
    let mut bytes = index.clone();
    bytes.extend_from_slice(&test_footer(Layout::V3, MAGIC, 0, 0, 0, index.len() as u64));
    assert_eq!(
        read_pak_listing(&mut Cursor::new(bytes)),
        Err(PakIndexError::Malformed("file count exceeds the cap"))
    );
}

#[test]
fn a_legacy_block_count_past_the_end_is_malformed() {
    let mut index = legacy_index(
        Layout::V7,
        "../../../",
        &[TestEntry {
            path: "Pal/A.uasset",
            blocks: 1,
            flags: 0,
        }],
    );
    let block_count_at = index.len() - (1 + 4) - 16 - 4;
    index[block_count_at..block_count_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut bytes = index.clone();
    bytes.extend_from_slice(&test_footer(Layout::V7, MAGIC, 0, 0, 0, index.len() as u64));
    assert!(matches!(
        read_pak_listing(&mut Cursor::new(bytes)),
        Err(PakIndexError::Malformed(_))
    ));
}

#[test]
fn a_truncated_legacy_entry_is_malformed() {
    let index = legacy_index(
        Layout::V3,
        "../../../",
        &[TestEntry {
            path: "Pal/A.uasset",
            blocks: 0,
            flags: 0,
        }],
    );
    let short = &index[..index.len() - 3];
    let mut bytes = short.to_vec();
    bytes.extend_from_slice(&test_footer(Layout::V3, MAGIC, 0, 0, 0, short.len() as u64));
    assert!(matches!(
        read_pak_listing(&mut Cursor::new(bytes)),
        Err(PakIndexError::Malformed(_))
    ));
}

#[test]
fn a_legacy_path_over_the_path_cap_is_malformed() {
    let long = "a".repeat(MAX_PATH_BYTES + 1);
    let bytes = test_legacy_pak(
        TestPakVersion::V3,
        "../../../",
        &[TestEntry {
            path: &long,
            blocks: 0,
            flags: 0,
        }],
    );
    assert_eq!(
        read_pak_listing(&mut Cursor::new(bytes)),
        Err(PakIndexError::Malformed("path exceeds the path cap"))
    );
}

#[test]
fn rejects_an_encrypted_index() {
    let mut bytes = vec![0u8; 50];
    bytes.extend_from_slice(&footer_bytes(MAGIC, 11, 1, 0, 0));
    let mut cursor = Cursor::new(bytes);
    assert_eq!(read_pak_listing(&mut cursor), Err(PakIndexError::Encrypted));
}

#[test]
fn rejects_a_pak_with_no_directory_index() {
    let mut primary = Vec::new();
    write_fstring(&mut primary, "../../../");
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&0u64.to_le_bytes());
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&0u32.to_le_bytes());

    let mut bytes = primary.clone();
    bytes.extend_from_slice(&footer_bytes(MAGIC, 11, 0, 0, primary.len() as u64));
    let mut cursor = Cursor::new(bytes);
    assert_eq!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::NoDirectoryIndex)
    );
}

#[test]
fn rejects_a_directory_index_offset_past_the_end() {
    let mut primary = Vec::new();
    write_fstring(&mut primary, "../../../");
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&0u64.to_le_bytes());
    primary.extend_from_slice(&0u32.to_le_bytes());
    primary.extend_from_slice(&1u32.to_le_bytes());
    primary.extend_from_slice(&999_999u64.to_le_bytes());
    primary.extend_from_slice(&10u64.to_le_bytes());
    primary.extend_from_slice(&[0u8; 20]);

    let mut bytes = primary.clone();
    bytes.extend_from_slice(&footer_bytes(MAGIC, 11, 0, 0, primary.len() as u64));
    let mut cursor = Cursor::new(bytes);
    assert!(matches!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::Malformed(_))
    ));
}

#[test]
fn rejects_a_file_count_larger_than_the_remaining_bytes() {
    let mut directory = Vec::new();
    directory.extend_from_slice(&1u32.to_le_bytes());
    write_fstring(&mut directory, "/");
    directory.extend_from_slice(&u32::MAX.to_le_bytes());

    let bytes = pak_with_directory(&directory);
    let mut cursor = Cursor::new(bytes);
    assert!(matches!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::Malformed(_))
    ));
}

#[test]
fn rejects_an_fstring_length_past_the_end() {
    let mut directory = Vec::new();
    directory.extend_from_slice(&1u32.to_le_bytes());
    directory.extend_from_slice(&100i32.to_le_bytes());

    let bytes = pak_with_directory(&directory);
    let mut cursor = Cursor::new(bytes);
    assert!(matches!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::Malformed(_))
    ));
}

#[test]
fn decodes_a_utf16_file_name() {
    let mut directory = Vec::new();
    directory.extend_from_slice(&1u32.to_le_bytes());
    write_fstring(&mut directory, "/");
    directory.extend_from_slice(&1u32.to_le_bytes());
    write_fstring_utf16(&mut directory, "Ünïcode.uasset");
    directory.extend_from_slice(&0i32.to_le_bytes());

    let bytes = pak_with_directory(&directory);
    let mut cursor = Cursor::new(bytes);
    let listing = read_pak_listing(&mut cursor).unwrap();
    assert_eq!(listing.files, vec!["Ünïcode.uasset".to_string()]);
}

#[test]
fn rejects_an_index_over_the_size_cap() {
    let mut bytes = vec![0u8; 50];
    bytes.extend_from_slice(&footer_bytes(MAGIC, 11, 0, 0, MAX_INDEX_BYTES + 1));
    let mut cursor = Cursor::new(bytes);
    assert_eq!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::Malformed("index exceeds the size cap"))
    );
}

#[test]
fn rejects_a_directory_name_over_the_path_cap() {
    let long_name = "a".repeat(MAX_PATH_BYTES + 1);
    let mut directory = Vec::new();
    directory.extend_from_slice(&1u32.to_le_bytes());
    write_fstring(&mut directory, &long_name);
    directory.extend_from_slice(&0u32.to_le_bytes());

    let bytes = pak_with_directory(&directory);
    let mut cursor = Cursor::new(bytes);
    assert_eq!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::Malformed(
            "directory name exceeds the path cap"
        ))
    );
}

#[test]
fn rejects_a_file_count_over_the_count_cap() {
    let mut directory = Vec::new();
    directory.extend_from_slice(&1u32.to_le_bytes());
    write_fstring(&mut directory, "/");
    let file_count = (MAX_FILE_COUNT + 1) as u32;
    directory.extend_from_slice(&file_count.to_le_bytes());
    for _ in 0..=MAX_FILE_COUNT {
        directory.extend_from_slice(&0i32.to_le_bytes());
        directory.extend_from_slice(&0i32.to_le_bytes());
    }

    let bytes = pak_with_directory(&directory);
    let mut cursor = Cursor::new(bytes);
    assert_eq!(
        read_pak_listing(&mut cursor),
        Err(PakIndexError::Malformed("file count exceeds the cap"))
    );
}

#[test]
fn skips_a_pruned_entry() {
    let mut directory = Vec::new();
    directory.extend_from_slice(&1u32.to_le_bytes());
    write_fstring(&mut directory, "/");
    directory.extend_from_slice(&2u32.to_le_bytes());
    write_fstring(&mut directory, "kept.uasset");
    directory.extend_from_slice(&0i32.to_le_bytes());
    write_fstring(&mut directory, "pruned.uasset");
    directory.extend_from_slice(&i32::MIN.to_le_bytes());

    let bytes = pak_with_directory(&directory);
    let mut cursor = Cursor::new(bytes);
    let listing = read_pak_listing(&mut cursor).unwrap();
    assert_eq!(listing.files, vec!["kept.uasset".to_string()]);
}

#[test]
fn asset_key_normalizes_common_extensions() {
    assert_eq!(
        asset_key("../../../", "Pal/Content/X.uexp"),
        "pal/content/x.uasset"
    );
    assert_eq!(
        asset_key("../../../", "Pal/Content/X.ubulk"),
        "pal/content/x.uasset"
    );
    assert_eq!(
        asset_key("../../../", "Pal/Content/X.uptnl"),
        "pal/content/x.uasset"
    );
    assert_eq!(
        asset_key("../../../", "Pal/Content/X.umap"),
        "pal/content/x.umap"
    );
}
