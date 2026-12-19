# Hop Count

Hop Count finds the shortest chain of real collaborations between two music artists, showing for each step how they worked together. The data comes from Discogs.

## Language

### The network

**Artist**:
One artist as Discogs knows them: a person or a group. A group is an artist too. Aliases belong to the same artist. Only artists with a connection, or a release they made music on, are in the network: someone Discogs credits only as a writer, designer or engineer is not.
_Avoid_: act, musician, node

**Alias**:
Another name under which an artist released music, such as Viktor Vaughn for MF DOOM. An alias is not a separate artist.
_Avoid_: pseudonym, stage name

**Name variation**:
Another way an artist's name was printed on a record, such as "MF Doom" for MF DOOM. Discogs keeps every way an artist was credited, mistakes included, so a name variation finds an artist but counts for less than their name or an alias.
_Avoid_: ANV, spelling

**Connection**:
Two artists who really worked together, "in the room together", of one of the kinds feature, production or member. Session musicians, writers, composers, mixing, mastering, samples and remixes don't count, not even when a composer is the main artist on a classical record.
_Avoid_: link, edge, relation

**Feature**:
Two artists are both credited as artist on the same track. Every guest artist is connected to the main artist; guest artists are connected to each other only if the track has at most three artists.
_Avoid_: guest spot, collab

**Production**:
One artist produced a track or album by the other. An executive producer doesn't count.
_Avoid_: beat, credit

**Member**:
A person is, or was, in a group.
_Avoid_: membership, band member

### The result

**Path**:
The shortest chain of connections between a from-artist and a to-artist. If there are several equally short ones, the path is the strongest: the one with the most tracks made together.
_Avoid_: chain

**Route**:
Any chain of connections from the from-artist to the to-artist as short as the path: the path is the strongest route, the others are other routes. The list behind "+N other routes" shows the 50 strongest routes, the path first, by strength: the number of tracks made together along the route. A route of that list can be opened: it is then shown in place of the path, with the proof track of each hop.
_Avoid_: alternative, chain

**Other route**:
Another way from the from-artist to the to-artist, through other artists, just as short as the path but not the path itself. More tracks by the same two artists are no other route. Counted up to a million; from there on the page says "1M+".
_Avoid_: alternative, other path

**Hop**:
One step in a path: exactly one connection. In the code and the API, a hop together with its proof track is called a `Link` (`links[i]` lies between `artists[i]` and `artists[i+1]`), after the design component HopLink. That is only a name in the code; in prose it stays "hop" or "connection". The same goes for the other component names taken from the design canvas, such as `PathChain` and `RelationLine`.
_Avoid_: jump, step, degree

**Proof track**:
The track shown with a connection as proof that the two artists worked together. For a production credited at album level, the proof is the album.
_Avoid_: example track, track

**Credits**:
The lines under the title of a proof track, one per role: the main artists without a label, then "Featuring", "Produced by" and "Co-produced by", then the role of an artist of the hop who is on none of those lines (such as a member's). The names are as printed on the record. Only roles that make a connection are shown; mixing, mastering and the like are not. A group as proof has no credits. In the code one line is a `CreditLine`.
_Avoid_: roles

**Unofficial release**:
A release not put out by the artist or the label, such as a bootleg or a leak. Doesn't count.
_Avoid_: bootleg, illegal pressing

**Placeholder**:
An artist Discogs credits in place of an unknown, absent or anonymous one, such as Unknown Artist, No Artist, Traditional or Anonymous, and Various or Guests where they are credited on a track. Nobody worked with a placeholder: it makes no connections.
_Avoid_: dummy artist, unknown

**Namesakes**:
Different artists with the same name, such as the two bands called Nirvana.
_Avoid_: duplicate names, duplicates
