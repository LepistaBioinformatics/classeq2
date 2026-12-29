# Classeq: A phylogenetic placer of sequences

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

The queries may be FASTA or FASTQ, plain or compressed with gzip. Besides the
command line and the API server, a watch mode
([`cls-watcher detect`](/docs/book/07-watch-a-directory.md)) places the files
of reads that arrive in a directory, on one or several databases, and raises
a notice when a target clade reaches a number of reads.

## Versions

From 1.0.0 the tool follows semantic versioning. Inside one major version the
placements of a database, the defaults, the options and the formats of the
outputs do not change: a later 1.x gives the results of 1.0.0, and a change
to any of them is a new major version.

## Visit the Classeq book

The Classeq book contains the documentation of the tool, including installation,
usage, and API documentation. This book is a work in progress, and we are
constantly updating it.

[▶️ 📚 Book](/docs/README.md)

## License

Classeq is licensed under the [Apache License, Version 2.0](LICENSE).
