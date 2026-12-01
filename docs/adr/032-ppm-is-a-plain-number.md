# ADR-032: Bare `ppm` is the plain number 10^-6, like `%`

Status: Proposed (owner to confirm)

## Context

ADR-006 made bare `ppm` an error, because parts per million by mass, by volume and by amount of
substance are different quantities. `%` has the same problem in principle (a percent by mass is
not a percent by volume) but is accepted as the number 0.01. Rejecting `ppm` while accepting `%`
was inconsistent for users, who write `ppm` as a number most of the time (BIPM SI Brochure, 9th
ed., section 5.4.7).

## Decision

* `ppm` is a plain dimensionless unit with the factor 10^-6, exactly like `%` and `permille`.
* It converts to every plain unit and to each composition unit (`ppmw`, `ppmv`, `ppmmol`), as
  `%` does. The composition units still never convert into each other (ADR-001, KL-37).
* `ppm` leaves `ambiguous.toml`. The explicit units stay for the case where the quantity matters.
* `permille` also has the sign `‰` (U+2030) as its symbol and alias, as `deg` has `°`.

## Consequences

The parser accepts `%` and `‰` as unit symbol characters, in `convert` and in `dimvexa calc`.
The benchmark must-refuse case ref-010 (`100 ppm` to `1`) no longer applies to Dimvexa and was
replaced by `ppmw` to `ppmv`. A config can no longer map bare `ppm` to a composition unit
(`ppm` already means a unit); the explicit units are the way to say which.

`1 ppm` to `ppmw`, `%`, `mg/kg` and `ratio` works. Nothing stops `ppm` from being read as a
mole fraction and then converted to `ppmw`: the number is the same, the meaning is the user's.
The error that said "use ppmw or ppmv or ppmmol" is gone. ADR-006 is amended for `ppm` only.
