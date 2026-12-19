# Rust voor de ingest en de server

De eigenaar kent geen Rust; Claude schrijft het grootste deel van de code. Toch kozen we Rust voor de ingest en de server, omdat het inlezen van de Discogs-dumps (meer dan 10 GB gezipte XML) daarin tientallen minuten kost in plaats van uren, en de server daarna maar twee kleine endpoints heeft. De frontend is React + TypeScript + Tailwind, zodat de eigenaar dat deel wel kan lezen.

## Gevolgen

Wat de eigenaar zelf moet kunnen aanpassen zonder Rust, zoals de tabel die Discogs-rollen indeelt in feature, productie, bandlid of weggooien, staat in een los tekstbestand en niet in de code.
