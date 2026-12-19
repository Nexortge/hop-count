# Rust for the ingest and the server

The owner doesn't know Rust; Claude writes most of the code. We still chose Rust for the ingest and the server, because reading the Discogs dumps (more than 10 GB of gzipped XML) takes tens of minutes in it instead of hours, and the server then only has two small endpoints. The frontend is React + TypeScript + Tailwind, so the owner can read that part.

## Consequences

Anything the owner must be able to change without Rust, such as the table that sorts Discogs roles into feature, production, member or discard, lives in a separate text file and not in the code.
