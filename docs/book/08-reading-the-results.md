# 8. Reading the Results: Cases 🔎

[🏠 Home](/README.md)

[📋 Summary](/docs/README.md)

---

This chapter reads the output of classeq2 through cases that were met while
the tool was evaluated: reads and genes of isolates whose origin was known,
and a field sample, the shotgun metagenome of the soil of a soybean trial
(96 runs, 400 million reads of 150 bases, placed on 45 databases of nine
bacterial groups and five marker genes). The numbers are those of that
evaluation; they change with the reference, so take them as the size of an
effect and check your own reference with `cls assess`
([2.6](/docs/book/02-build-db.md#26-check-a-reference-before-building)).

The statuses and messages named here are listed in
[3.9](/docs/book/03-place-sequence-cli.md#39-statuses-messages-and-errors).

## 8.1 What a record says, and what it does not

A record of `--out-format jsonl`, with illustrative values. In the file a
record is one line; it is shown here over several, to be read:

```json
{
  "query": "read-17",
  "code": "MaxResolutionReached: Evidence below threshold",
  "annotations": [
    {
      "clade": 0,
      "meta": [
        {
          "SciName": "Xanthomonas"
        },
        {
          "Rank": "genus"
        }
      ]
    },
    {
      "clade": 82,
      "meta": [
        {
          "SciName": "Xanthomonas citri"
        },
        {
          "Rank": "species"
        }
      ]
    }
  ],
  "placement": {
    "status": "MaxResolutionReached",
    "clade": 85,
    "message": "Evidence below threshold"
  },
  "scores": {
    "coverage": 0.91,
    "evidence": 34,
    "rival": 0
  }
}
```

| Field | Read it as |
|---|---|
| `placement.clade` | The deepest clade the query could be told to belong to. A number for an internal clade; for a leaf (`IdentityFound`), an object with the `id` and the `name` of the reference sequence. |
| `annotations` | The named clades on the way from the root to the placement, the root first. The last one is the name to report. A record with only the root says "of the group, no more". |
| `code` | The status and, after the colon, why the descent stopped there. |
| `scores.coverage` | The share of the query's k-mers indexed under the placed clade. It is **not** the match coverage of `-m`, which is measured at the root: a read that passed `-m 0.7` may carry 0.3 here, when it was placed on a small clade. |
| `scores.evidence`, `scores.rival` | The k-mers specific to the clade that was entered last, and those of its strongest sibling. |

Three things a record does not say:

- **It does not say that the organism is in the sample.** It says that this
  sequence is nearer to that clade than to the rest of the reference. What
  the reference does not hold cannot be named, and a relative that is absent
  from it is either refused or placed on its nearest neighbour.
- **A refusal is an answer.** `Unclassifiable` means "not from this
  reference", which is what most reads of a mixed sample are.
- **One record is weak, a count is not.** Every case below is read on the
  number of reads at a clade, not on one read.

## 8.2 Cases with sequences of known origin

Reads of 150 bases of a protein-coding gene, defaults of `cls place`. A range
is the lowest and the highest of the groups.

| What you see | What it was, in the evaluation | Read it as |
|---|---|---|
| Most reads at one species, part of them `IdentityFound` on its leaves, a few at the genus | Reads of a species that the reference holds. Of the reads of the references, none was refused, and 78% were named to the species (27% to 100% by database); the rest stopped higher | The species. The reads that stop at the genus fall on stretches of the gene that the species share: they are not a second organism |
| Reads at a species, almost none on a leaf, `Evidence below threshold` | A strain that the reference does not hold, of a species it holds: 1% to 6% of such reads are refused | The species. `IdentityFound` on a leaf is not needed to name it, and it is not proof of that strain: a leaf is taken whenever one sequence holds the read's k-mers alone |
| Reads at a clade above the species, `Query more distant than the clade's leaves`, and a large share refused | A species that the reference does not hold, of a group it holds: a third to nearly all of its reads are refused (31% to 96%) | "Of this clade, and not one of its species." Do not report the nearest species. A high refusal with the rest stopping above the species is the mark of something new to the reference |
| Reads at the root, `No k-mer specific to a child of the root` | Reads of a stretch that the whole reference shares. In the sample of the `bur-reca` database, 40 reads of *Burkholderia pseudomallei* end here, named only as *Burkholderia* | Of the group; the gene cannot say more for that stretch. Count them for the genus and for no species |
| Nearly everything refused, `Insufficient kmers coverage` | Reads of another genus: 1% of them were placed (up to 5% on one group), 0.2% on four groups kept apart as a test | Not from this reference. The few that pass are the next case |
| A few reads at the root or at one species, among many refused | In the sample of the `xan-gyrb` database: of 100 reads of *Stenotrophomonas maltophilia*, 94 refused and 6 placed as *Xanthomonas*; of 100 of *Lysobacter capsici*, 1 placed as *X. citri* | A near genus that the reference does not hold. A handful of placements beside a mass of refusals of the same gene is not a finding |
| A whole gene refused, where its reads were placed | Full-length genes of a clade removed from the reference: 28% to 30% refused, 60% to 62% placed right, 8% to 9% wrong | The gate asks half of the k-mers of the query; a long sequence of a new species misses it more easily than a short read of a conserved stretch. Lower `-m`, or use an aligner-based placer for whole genes |
| Most queries refused on a reference that spans a kingdom | 18S of eukaryotes: 62% of the sequences of clades removed from the reference are refused at the default | The reference is too wide for the default. Use `-m screening`, a number, or `-m isolate` |

Two readings that are wrong and common:

- **The deepest placement is not the best one.** With `--no-evidence-rule`
  the descent follows the best child by any margin; reads of a lineage the
  reference lacks then end in a sister species. A stop above the species is the information.
- **The share of reads is not the share of cells.** The reads placed on a
  species depend on how much of the gene tells it apart from its neighbours.
  Compare the same species between samples, not two species within a sample.

## 8.3 Cases of a field sample

The soil was read with `-m environmental`. Of 400 million reads, 1,016 were
placed (0.0003%): five genes are a small part of a genome, and most of a soil
is of no reference. Each placed read was checked against the same genes of
the representative genomes of GTDB, and is right when its best hit is of the
genus of the reference.

| Group | Reads placed | Right | What the case shows |
|---|---|---|---|
| *Streptomyces* | 777 | 713 (92%) | An abundant genus: reads on all five genes, from the first files on |
| *Pseudomonas* | 82 | 82 | A genus in low number, and right: 51 of the reads reach a species |
| *Mycobacterium* | 54 | 49 | Right, and almost all on one gene (51 on rpoB) |
| *Burkholderia* | 42 | 33 | Right in the main, few reads |
| *Xanthomonas* | 59 | 11 (19%) | Mostly reads of other genera of the same family |
| *Bacillus subtilis* group | 2 | 2 | Present and below any threshold |
| *Bacteroides*, *Vibrio*, *Staphylococcus* | 0 | | Nothing placed |

**An abundant group (*Streptomyces*).** The reads arrive on every gene, the
count grows with each file, and they spread over the tree: 122 at the root,
318 between the root and a species, 337 on species, the largest with 72
reads. This is what presence looks like. The eight per cent of wrong reads
are of sister genera (*Actinacidiphila* and *Kitasatospora* first) and
follow the same spread, so the count of the genus stands and a species with a handful of
reads does not.

**Relatives that the reference does not hold (*Xanthomonas*).** 48 of the 59
reads are of other genera, 21 of them of *Stenotrophomonas* and most of the
rest of *Lysobacter*, *Pseudoxanthomonas*, *Luteimonas* and *Thermomonas*:
near genera of the same order, none of them in the reference. Nothing in a
record tells them from the right ones. Over the whole sample the wrong reads
carry the same messages and the same evidence as the right ones (a median of
30 specific k-mers against 34), and their best hit is nearly identical to a
genome of the other genus. What tells them is
the count:

- the reads do not gather: 42 of the 59 stop above every species, and no
  species collects five reads, where *Pseudomonas*, with as few reads, puts
  18 on one species;
- two of the five genes carry almost all of them (25 and 26 reads; 2, 2 and
  4 on the others).

Raising the gate does not remove them (`-m 0.8`: 31 placed, 8 right), and
neither does asking that two genes agree, since the relatives are there on
every gene. Asking for a species does: no species of *Xanthomonas* reaches
five reads. For a genus whose near relatives are common in the sample and
absent from the reference, set the target at the species, or add the
relatives to the reference so that their reads have a clade of their own.

**A genus named otherwise by another taxonomy (*Pseudomonas*).** The 82
reads were first counted as wrong. The reference follows the NCBI taxonomy,
and GTDB, used for the check, gives another name (*Aquipseudomonas*) to the
genus that holds 18 of its 20 species, *P. putida* and *P. syringae* among
them. Before calling a placement wrong against another database, compare the
species and the genomes, not the genus names.

**Few reads, all on one gene (*Mycobacterium*).** 51 of the 54 reads are of
rpoB and 49 are right. A rule that asks for two genes would discard this
group, the cleanest after *Streptomyces*. Agreement between genes guards
against chance; it does not guard against relatives, and it costs the groups
whose genes are not equally telling.

**Present and not reported (*Bacillus subtilis* group).** Two reads in 400
million, both right. No notice was raised, and none should be at this depth.
The absence of placements says that the group is below what five genes can
show at that depth, not that it is absent.

**The gate, on this sample.** Reads of the five genes, all groups:

| `-m` | Reads placed | Right |
|---|---|---|
| `isolate` | 7,763 | 1,434 (18%) |
| `screening` (0.3) | 5,285 | 2,073 (39%) |
| `community` (0.5) | 1,898 | 1,361 (72%) |
| `environmental` (0.7) | 1,003 | 882 (88%) |
| 0.8 | 678 | 620 (91%) |

In soil almost every read of a gene comes from a genus outside the
reference, so a gate that lets one in a hundred through fills the output with
them. From `community` to `environmental` the right reads fall by a third
and the wrong ones by three quarters.

## 8.4 Before reporting a group from a mixed sample

1. **How many reads, on how many genes?** A group told by ten reads of one
   gene is a lead; the same on three genes, growing with the depth, is a
   result.
2. **Do the reads gather?** Reads of an organism that the reference holds
   collect on a species and on its leaves. Reads that stay at the root and
   at unnamed clades, a few on each of several species, point to a relative.
3. **Which relatives of the group live in this kind of sample, and are they
   in the reference?** If they are not, their reads have nowhere else to go.
   `cls assess` does not measure this: it tests sequences of the reference
   only.
4. **Is the gate that of the sample?** `-m environmental` where the group is
   rare; the default for a community; `-m isolate` for an isolate
   ([3.4](/docs/book/03-place-sequence-cli.md#choosing-the-match-coverage--m)).
5. **Check a sample of the placed reads elsewhere** (BLAST against a wide
   database), comparing species and genomes and not only genus names.
6. **Say what was not seen.** No placement is "under the limit of this
   depth", with the depth given.

In the watch mode ([chapter 7](/docs/book/07-watch-a-directory.md)) the same
reading applies to a notice: `report.tsv` gives the reads by clade, and the
files of `placed/` the records behind them.

---

[◀️ Prev | Watch a Directory for Target Organisms](/docs/book/07-watch-a-directory.md)
