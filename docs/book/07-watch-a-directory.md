# 7. Watch a Directory for Target Organisms 🔭

[🏠 Home](/README.md)

[📋 Summary](/docs/README.md)

---

`cls-watcher detect` watches a directory in which files of reads arrive, as
they leave a sequencer or a demultiplexing step. Each new file is placed on
one or several databases, and a notice is raised when a clade of interest,
a *target*, reaches a number of reads. It runs unattended: it keeps its state
on disk, and a restart neither repeats nor skips a file.

It is another command of the program of chapter 4. The command of that
chapter, `cls-watcher watch`, runs the analyses sent through the API and is
not changed by this one.

## 7.1 The configuration file

```yaml
directory: /data/run42/fastq      # where the files of reads arrive
pattern: "*.fastq.gz"             # the file names to take
output: /data/run42/detection     # results and state
intervalInSeconds: 10             # between two scans (default 10)
threads: 4                        # default 1
matchCoverage: environmental      # as -m of cls place (default community)
databases:
  - name: xan-gyrb
    database: /db/xan-gyrb/xan-gyrb.cls
    annotations: /db/xan-gyrb/annotations.yaml
    targets:
      - name: Xanthomonas citri
        minReads: 50
      - taxid: 347                # Xanthomonas oryzae
        minReads: 100
      - name: Xanthomonas
        rank: genus
        minReads: 1000
  - name: bsub-gyrb
    database: /db/bsub-gyrb/bsub-gyrb.cls
    annotations: /db/bsub-gyrb/annotations.yaml
    targets:
      - clade: 0
        minReads: 5
```

| Field | Meaning |
|---|---|
| `directory` | The directory that is scanned. Sub-directories are not entered. |
| `pattern` | Applied to the file name: `*` is any run of characters and `?` is one character. |
| `output` | The directory of the results. It is created if missing. |
| `intervalInSeconds` | Seconds between two scans of the directory. |
| `threads` | Threads used to place the reads of a file. |
| `matchCoverage` | The gate at the root, as `-m` of `cls place`: `isolate`, `screening`, `community`, `environmental` or a number from 0 to 1 ([3.4](/docs/book/03-place-sequence-cli.md#choosing-the-match-coverage--m)). For a sample in which the target is rare, such as soil, `environmental` gives the fewest false notices. |
| `databases` | One or more databases, each with a `name` of your choice, the `database` file, its `annotations` (optional) and its `targets` (optional). |

A target is given in one of three ways, and in one only:

| Field | The target is |
|---|---|
| `name` | Every clade annotated with that scientific name, whatever the case of the letters. `rank` may be added to tell apart two clades of the same name, a genus and a group for example. |
| `taxid` | The clade annotated with that identifier of the NCBI taxonomy. |
| `clade` | The clade of that number in the database. It needs no annotations. |

A read counts for a target when it is placed at the clade of the target or at
any clade under it. When a name is on several clades, one inside another or
side by side, each read counts once. `minReads` is the number of reads, summed
over all the files, at which the notice is raised.

The watcher stops at the start, with a message that names the target, when a
target matches no clade of its database, or is given in two ways. A field that
is not in the table above is refused in the same way.

The databases of `cls db fetch`
([3.8](/docs/book/03-place-sequence-cli.md#38-ready-made-databases-cls-db))
come with their annotations, and `species.tsv` in each package lists the names
and the identifiers that can be used as targets.

## 7.2 Run it

```bash
cls-watcher detect -c detect.yaml
```

The watcher scans the directory, waits `intervalInSeconds`, and scans again,
until it is stopped with Ctrl-C. A file that was already in the directory
when the watcher started is treated as any other.

```bash
cls-watcher detect -c detect.yaml --once
```

With `--once` the files that are in the directory now are processed and the
program ends. The files are then taken as complete, with no wait.

## 7.3 Which files are read, and when

- **Format.** FASTA or FASTQ, plain or compressed with gzip. The format is
  told from the content of the file and not from its name; the name only
  has to match `pattern`. `cls place` takes the same four forms.
- **A file is read when it stopped growing.** Its size must be the same on
  two scans in a row, so a file that is still being copied is not read in
  part. The first scan after a file appears only notes its size.
- **A file is read once.** Files are known by their name: a file that comes
  back with a name already processed is not read again.
- **A file that cannot be read** (it is neither FASTA nor FASTQ, or a record
  is cut short) is recorded with its error and is not tried again. To have it
  read after it was repaired, give it another name.

A FASTQ or compressed file is first written as FASTA to a temporary file in
`<output>/work`, which is removed when the file was placed. Leave room there
for the largest file of reads, uncompressed.

## 7.4 What is written

All in the `output` directory, and all written again after each file:

| File | Content |
|---|---|
| `placed/<file>.<database>.jsonl` | The records of the reads of that file that were placed on that database, as `cls place --out-format jsonl` writes them ([3.2](/docs/book/03-place-sequence-cli.md#32-output-format)). The reads that were refused are counted and not kept. There is no such file when no read was placed. |
| `report.tsv` | The running total. One line per database and named clade: clade number, name, rank, taxid, reads placed at the clade or under it, number of files in which it appeared, the first of those files, and, for a target, its `minReads` and `yes` once its notice was raised. |
| `files.tsv` | One line per file: size, reads, seconds taken, time at which it ended, the error if there was one, and the reads placed on each database. |
| `notices.jsonl` | One line per notice. |
| `state.json` | The state from which the watcher starts again. Do not edit it; remove it, with the rest of the directory, to start from nothing. |

A notice. In the file it is one line; it is shown here over several, to be
read:

```json
{
  "time": "2026-12-29T22:21:56.844207459+00:00",
  "database": "xan-gyrb",
  "target": "Xanthomonas citri",
  "clades": [
    82
  ],
  "reads": 142,
  "minReads": 50,
  "file": "lane1.fastq.gz",
  "filesProcessed": 1,
  "readsProcessed": 1400
}
```

`reads` is the number of reads of the target when the notice was raised,
`file` the file that took it over `minReads`, and `filesProcessed` and
`readsProcessed` how much had been read by then. A notice is raised once for
each target of each database; later files add to `report.tsv` and raise no
second notice. The notice is also written to the log, at the level `warn`:

```
WARN  Target found, database: "xan-gyrb", target: "Xanthomonas citri", reads: 142, file: "lane1.fastq.gz", filesProcessed: 1, readsProcessed: 1400
```

## 7.5 Reading a notice

A notice says that reads were placed at a clade; it is as right as those
placements are. Three things bear on it.

- **The reference decides what a read can be told from.** A read of an
  organism that the reference does not hold, and that is close to one it
  holds, can be placed. Chapter 3 gives the measurements
  ([3.6](/docs/book/03-place-sequence-cli.md#36-when-to-use-classeq2)), and
  [3.4](/docs/book/03-place-sequence-cli.md#choosing-the-match-coverage--m)
  how the match coverage trades reads of the target for reads of others.
- **A marker gene is a small part of a genome.** In shotgun reads, few reads
  are of the gene of the database, so a rare target takes many reads of the
  sample to reach `minReads`. Amplicons of the gene reach it at once.
- **One gene names a species or a clade,** not always a strain or a pathovar.

Set `minReads` above the number of reads that a sample without the target
gives. A run of the watcher on such a sample shows that number in
`report.tsv`. The statuses and messages of the placed records are listed in
[3.9](/docs/book/03-place-sequence-cli.md#39-statuses-messages-and-errors),
and [chapter 8](/docs/book/08-reading-the-results.md) reads the notices of a
soil metagenome, the right ones and the false ones.

---

[◀️ Prev | Telemetry and Benchmark](/docs/book/06-telemetry-and-benchmark.md)

[▶️ Next | Reading the Results: Cases](/docs/book/08-reading-the-results.md)
