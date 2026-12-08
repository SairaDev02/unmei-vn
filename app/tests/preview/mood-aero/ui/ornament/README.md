# Aero's ornament art

`glare.png` is the sun glint the title tree draws as its image node
(`surfaces/title.ron`). The prototype paints its glint with a CSS radial
gradient, so this file is new rather than copied.

- **Shape:** 256 × 256, RGBA, 9,389 bytes: a white disc whose alpha falls as
  `(1 - distance / radius)^2`, so it reaches zero at the rim with no edge.
- **Made for this ticket:** generated with Pillow at the slice-3 build (#123);
  the title's `stretch` fit scales the soft highlight to `spacing.sun-size`.
- **Terms:** generated for this repository; no third-party rights apply.
