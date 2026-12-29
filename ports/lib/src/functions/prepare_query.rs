use anyhow::{bail, Context, Result};
use flate2::read::MultiGzDecoder;
use std::{
    fs::File,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// A file of queries in the form placement reads: FASTA, not compressed.
///
/// A FASTA file is used where it is. A FASTQ file, or either format
/// compressed with gzip, is written as FASTA to a temporary file, which is
/// removed when this value is dropped.
#[derive(Debug)]
pub struct PreparedQuery {
    path: PathBuf,
    temporary: bool,
}

impl PreparedQuery {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// True when the queries were converted to a temporary FASTA file.
    pub fn is_temporary(&self) -> bool {
        self.temporary
    }
}

impl Drop for PreparedQuery {
    fn drop(&mut self) {
        if self.temporary {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Make a file of reads readable by placement.
///
/// The format is told from the content, not from the name: the gzip magic
/// number, then the first character of the first line (`>` for FASTA, `@`
/// for FASTQ). FASTQ records take four lines each. The temporary file, when
/// one is needed, is created in `temp_dir`.
pub fn prepare_query(path: &Path, temp_dir: &Path) -> Result<PreparedQuery> {
    let mut magic = [0u8; 2];
    let read = File::open(path)
        .with_context(|| format!("Could not open {path:?}"))?
        .read(&mut magic)?;

    let gzip = read == 2 && magic == [0x1f, 0x8b];

    let file = File::open(path)?;
    let mut reader: Box<dyn BufRead> = if gzip {
        Box::new(BufReader::new(MultiGzDecoder::new(file)))
    } else {
        Box::new(BufReader::new(file))
    };

    let first = reader.fill_buf()?.first().copied();

    // A file that is not compressed and is not FASTQ goes to placement as
    // it is, which reports an empty or a malformed FASTA as it always did.
    if !gzip && first != Some(b'@') {
        return Ok(PreparedQuery {
            path: path.to_path_buf(),
            temporary: false,
        });
    }

    if let Some(other) = first.filter(|c| ![b'>', b'@'].contains(c)) {
        bail!(
            "{path:?} is neither FASTA nor FASTQ: it starts with {:?}",
            other as char
        );
    }

    std::fs::create_dir_all(temp_dir)?;
    let temp_path = temp_dir.join(format!(
        "cls-query-{}.fasta",
        Uuid::new_v4().to_string().replace('-', "")
    ));

    // Built before the copy so that the file is removed if the copy fails.
    let prepared = PreparedQuery {
        path: temp_path.to_owned(),
        temporary: true,
    };

    let mut writer = BufWriter::new(File::create(&temp_path)?);

    if first != Some(b'@') {
        std::io::copy(&mut reader, &mut writer)?;
    } else {
        fastq_to_fasta(reader, &mut writer, path)?;
    }

    writer.flush()?;
    Ok(prepared)
}

fn fastq_to_fasta(
    reader: impl BufRead,
    writer: &mut impl Write,
    path: &Path,
) -> Result<()> {
    let mut lines = reader.lines();
    let mut record = 0usize;

    while let Some(header) = lines.next() {
        let header = header?;

        if header.is_empty() {
            continue;
        }

        record += 1;

        let Some(name) = header.strip_prefix('@') else {
            bail!("{path:?}: record {record} does not start with '@'");
        };

        let (Some(sequence), Some(plus), Some(_quality)) =
            (lines.next(), lines.next(), lines.next())
        else {
            bail!("{path:?}: record {record} is cut short");
        };

        if !plus?.starts_with('+') {
            bail!("{path:?}: record {record} has no '+' line");
        }

        writeln!(writer, ">{name}\n{}", sequence?)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};

    const FASTA: &str = ">a\nACGT\n>b desc\nGGCC\n";
    const FASTQ: &str = "@a\nACGT\n+\nIIII\n@b desc\nGGCC\n+b\n@III\n";

    fn gz(content: &str) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(content.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn plain_fasta_is_used_where_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("q.fasta");
        std::fs::write(&path, FASTA).unwrap();

        let prepared = prepare_query(&path, dir.path()).unwrap();

        assert!(!prepared.is_temporary());
        assert_eq!(prepared.path(), path);
    }

    #[test]
    fn fastq_and_gzip_become_the_same_fasta() {
        let dir = tempfile::tempdir().unwrap();

        // The name says nothing: the content decides.
        for (name, content) in [
            ("q.fastq", FASTQ.as_bytes().to_vec()),
            ("q.fq.gz", gz(FASTQ)),
            ("q.fa.gz", gz(FASTA)),
            ("reads.txt", gz(FASTQ)),
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, content).unwrap();

            let prepared = prepare_query(&path, dir.path()).unwrap();
            let temp = prepared.path().to_path_buf();

            assert!(prepared.is_temporary(), "{name}");
            assert_eq!(std::fs::read_to_string(&temp).unwrap(), FASTA);

            drop(prepared);
            assert!(!temp.exists(), "{name}: temporary file left behind");
            assert!(path.exists(), "{name}: the input was removed");
        }
    }

    #[test]
    fn a_broken_fastq_is_an_error_and_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("q.fastq");
        std::fs::write(&path, "@a\nACGT\n+\n").unwrap();

        assert!(prepare_query(&path, dir.path()).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        std::fs::write(&path, gz("ACGT\n")).unwrap();
        assert!(prepare_query(&path, dir.path()).is_err());
    }

    #[test]
    fn what_is_not_fastq_nor_gzip_is_left_to_placement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("q.fasta");

        for content in ["", "ACGT\n"] {
            std::fs::write(&path, content).unwrap();
            assert!(!prepare_query(&path, dir.path()).unwrap().is_temporary());
        }
    }
}
