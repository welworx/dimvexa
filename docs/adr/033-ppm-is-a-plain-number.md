# ADR-033: Bare `ppm` is the plain number 10^-6, like `%`; no ppmw, ppmv or ppmmol

Status: Proposed (owner to confirm)

## Context

ADR-006 made bare `ppm` an error, because parts per million by mass, by volume and by amount of
substance are different quantities. `%` has the same problem in principle (a percent by mass is
not a percent by volume) but is accepted as the number 0.01. Rejecting `ppm` while accepting `%`
was inconsistent for users, who write `ppm` as a number most of the time (BIPM SI Brochure, 9th
ed., section 5.4.7).

A first version of this change added `ppmw`, `ppmv` and `ppmmol` with composition kinds, so that a
mass fraction would never convert to a volume fraction. It was dropped: the SI Brochure, NIST
SP 811 and ISO 80000-1 say that information about the quantity does not belong in a unit symbol,
the unit is `ppm`, and with plain `ppm` accepted the guard was easy to bypass (`ppmw` to `ppm`
to `ppmv`). It also made the kinds leak into compound units, sums and powers.

## Decision

* `ppm` is a plain dimensionless unit with the factor 10^-6, exactly like `%`, `permille` and
  `ratio`. It leaves `ambiguous.toml`.
* There are no `ppmw`, `ppmv` or `ppmmol` units and no composition kinds. Mass, volume and mole
  fractions stay a matter for the caller (ADR-001: no conversion between them without data).
* `permille` also has the sign `‰` (U+2030) as its symbol and alias, as `deg` has `°`.
* `%` and `‰` are unit symbol characters, in `convert` and in `dimvexa calc`. A number
  directly after one of them is a parse error (`10%3`, `%2`), never a power; `%^2` is the power.

## Consequences

`1 ppm` converts to `%`, `mg/kg`, `ratio` and `1`. Nothing says whether it was by mass, volume
or amount of substance: the number is the same and the meaning is the user's. A config that maps
or defines `ppm`, `ratio`, `permille` or `%` no longer loads. The benchmark must-refuse case
ref-010 (`100 ppm` to `1`) became an ambiguous name that stays refused (`cup`). ADR-006 is
amended for `ppm` only.
