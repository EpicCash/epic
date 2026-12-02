// Copyright 2019 The Grin Developers
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use epic_util as util;

use crate::util::zip;
use ::zip as zip_rs;
use zip_rs::write::SimpleFileOptions;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[test]
fn zip_unzip() {
	let root = Path::new("target/tmp");
	let zip_path = root.join("zipped.zip");
	let path = root.join("to_zip");

	// Some files we want to use for testing our zip file.
	{
		fs::create_dir_all(&path).unwrap();

		let mut file = File::create(path.join("foo.txt")).unwrap();
		file.write_all(b"Hello, world!").unwrap();

		let mut file = File::create(path.join("bar.txt")).unwrap();
		file.write_all(b"This, was unexpected!").unwrap();

		let mut file = File::create(path.join("wat.txt")).unwrap();
		file.write_all(b"Goodbye, world!").unwrap();

		let sub_path = path.join("sub");
		fs::create_dir_all(&sub_path).unwrap();
		let mut file = File::create(sub_path.join("lorem.txt")).unwrap();
		file.write_all(b"Lorem ipsum dolor sit amet, consectetur adipiscing elit")
			.unwrap();
	}

	// Create our zip file using an explicit (sub)set of the above files.
	{
		// List of files to be accepted when creating the zip and extracting from the zip.
		// Note: "wat.txt" is not included in the list of files (hence it is excluded).
		let files = vec![
			PathBuf::from("foo.txt"),
			PathBuf::from("bar.txt"),
			PathBuf::from("sub/lorem.txt"),
		];

		let zip_file = File::create(&zip_path).unwrap();
		zip::create_zip(&zip_file, &path, files).unwrap();
		zip_file.sync_all().unwrap();
	}

	assert!(zip_path.exists());
	assert!(zip_path.is_file());
	assert!(zip_path.metadata().unwrap().len() > 300);

	let zip_file = File::open(zip_path).unwrap();

	{
		let dest_dir = root.join("unzipped");
		fs::create_dir_all(&dest_dir).unwrap();

		// List of files to extract from the zip.
		// Note: we do not extract "wat.txt" here, even if present in the zip.
		let files = vec![PathBuf::from("foo.txt"), PathBuf::from("sub/lorem.txt")];

		zip::extract_files(zip_file, &dest_dir, files).unwrap();

		assert!(dest_dir.join("foo.txt").is_file());

		// Check we did not extract "bar.txt" from the zip file.
		// We should *only* extract the files explicitly listed.
		assert!(!dest_dir.join("bar.txt").exists());

		let sub_path = dest_dir.join("sub");
		assert!(sub_path.is_dir());

		let lorem = sub_path.join("lorem.txt");
		assert!(lorem.is_file());
		assert_eq!(
			fs::read_to_string(lorem).unwrap(),
			"Lorem ipsum dolor sit amet, consectetur adipiscing elit"
		);
	}
}

#[test]
fn extract_rejects_inconsistent_headers() {
	let root = Path::new("target/tmp/zip_inconsistent_headers");
	if root.exists() {
		fs::remove_dir_all(root).unwrap();
	}
	let source = root.join("source");
	let dest = root.join("dest");
	let relative = PathBuf::from("kernel/pmmr_data.bin");
	fs::create_dir_all(source.join("kernel")).unwrap();
	fs::create_dir_all(&dest).unwrap();
	fs::write(source.join(&relative), b"txhashset data").unwrap();

	let archive_path = root.join("inconsistent.zip");
	let archive = File::create(&archive_path).unwrap();
	zip::create_zip(&archive, &source, vec![relative.clone()]).unwrap();
	drop(archive);

	let local_name = b"kernel/pmmr_data.bin";
	let cloaked_name = b"output/pmmr_data.bin";
	let mut bytes = fs::read(&archive_path).unwrap();
	let offset = bytes
		.windows(local_name.len())
		.position(|window| window == local_name)
		.unwrap();
	bytes[offset..offset + local_name.len()].copy_from_slice(cloaked_name);
	fs::write(&archive_path, bytes).unwrap();

	let error = zip::extract_files(File::open(archive_path).unwrap(), &dest, vec![relative])
		.unwrap_err();
	assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
	assert!(!dest.join("kernel/pmmr_data.bin").exists());
}

#[test]
fn extract_rejects_traversal_and_does_not_create_symlinks() {
	let root = Path::new("target/tmp/zip_unsafe_entries");
	if root.exists() {
		fs::remove_dir_all(root).unwrap();
	}
	let dest = root.join("dest");
	fs::create_dir_all(&dest).unwrap();

	let traversal_archive = root.join("traversal.zip");
	let mut writer = zip_rs::ZipWriter::new(File::create(&traversal_archive).unwrap());
	writer
		.start_file("../outside.bin", SimpleFileOptions::default())
		.unwrap();
	writer.write_all(b"outside").unwrap();
	writer.finish().unwrap();
	let error = zip::extract_files(
		File::open(traversal_archive).unwrap(),
		&dest,
		vec![PathBuf::from("../outside.bin")],
	)
	.unwrap_err();
	assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
	assert!(!root.join("outside.bin").exists());

	let symlink_archive = root.join("symlink.zip");
	let mut writer = zip_rs::ZipWriter::new(File::create(&symlink_archive).unwrap());
	writer
		.add_symlink(
			"kernel/pmmr_data.bin",
			"../../outside.bin",
			SimpleFileOptions::default(),
		)
		.unwrap();
	writer.finish().unwrap();
	zip::extract_files(
		File::open(symlink_archive).unwrap(),
		&dest,
		vec![PathBuf::from("kernel/pmmr_data.bin")],
	)
	.unwrap();
	let extracted = dest.join("kernel/pmmr_data.bin");
	assert!(extracted.is_file());
	assert!(!fs::symlink_metadata(extracted).unwrap().file_type().is_symlink());
	assert!(!root.join("outside.bin").exists());
}
