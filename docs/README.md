# Table of Contents

[🏠 Home](/README.md)

___

## Introduction

Classeq is an alignment-free phylogenetic placer of sequences. It places
sequences on a reference tree from their k-mer composition, without aligning
them.

It is made to classify many short reads of a protein-coding marker when the
reference does not cover everything in the sample: it runs at the speed and
memory of a k-mer tool, and it refuses sequences from outside the reference
with a threshold on the share of k-mers the query has in common with it, set
by the kind of sample
([`-m`](/docs/book/03-place-sequence-cli.md#choosing-the-match-coverage--m)).
[When to use classeq2](/docs/book/03-place-sequence-cli.md#36-when-to-use-classeq2)
gives the comparison with other tools and the cases where another tool is the
better choice.

The placement process should be done from the command line interface (CLI) or
using the application programming interface (API) server. The CLI is the primary
way to use the tool, but the API server can be used to place sequences in a
distributed way. A watch mode places the files of reads that arrive in a
directory and tells when a clade of interest is found. The queries may be
FASTA or FASTQ, plain or compressed with gzip.

- [01. Installation ⚙️](/docs/book/01-installation.md)
- [02. Build Database 🏗️](/docs/book/02-build-db.md): rooting, building, the database format, `cls assess`
- [03. Place Sequences with CLI </>](/docs/book/03-place-sequence-cli.md): output, the evidence rule, calibrated databases, refused queries, when to use classeq2, clade annotations, ready-made databases, the [list of statuses, messages and errors](/docs/book/03-place-sequence-cli.md#39-statuses-messages-and-errors)
- [04. Configure the API server 🔧](/docs/book/04-configure-api-server.md)
- [05. Place Sequences using the API 🔗](/docs/book/05-submit-placement-to-api.md)
- [06. Telemetry and Benchmarking Classeq 🕒](/docs/book/06-telemetry-and-benchmark.md)
- [07. Watch a Directory for Target Organisms 🔭](/docs/book/07-watch-a-directory.md): files of reads placed as they arrive, on one or several databases, with a notice when a target clade reaches a number of reads
- [08. Reading the Results: Cases 🔎](/docs/book/08-reading-the-results.md): what a record says, cases of isolates and of a field sample, and what to check before reporting a group
