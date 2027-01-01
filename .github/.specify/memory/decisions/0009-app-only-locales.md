# App-Only Locales

## Status

Accepted on 2027-01-01 with cycle 026. This record
supersedes the locale point of decision 0007. The
rest of decision 0007 stands.

## Context and Problem Statement

Decision 0007 kept the backend locale catalogs,
compiled in with `include_str`, because the API
error body and the domain display labels were
localized on the server. The app then grew its own
catalogs with the same keys. On 2027-01-01 the
backend catalogs held 311 keys and the app
catalogs 357 keys, with 307 identical keys in
both. The backend code referenced 44 keys. The
duplication bought drift risk and dead weight.
The owner ordered the backend catalogs removed:
only the app translates.

## Considered Options

1. Keep both catalogs. No contract change. The
   drift risk and the dead keys stay.
2. Slim the backend catalogs to the referenced
   keys. Less dead weight. Two catalogs and two
   translation paths stay.
3. Remove the backend catalogs. The API returns
   codes, message keys, arguments, and structured
   data. The app renders every display string.

## Decision Outcome

Chosen option: option 3, in cycle 026. The error
body and the auth message body carry keys and
arguments only. The forecast reason, statistic
rows, and distribution bands carry structured
values that the app formats. The backend keeps
language resolution and validation for the user
preference and the email language. The auth email
templates stay a hardcoded backend match, because
mail leaves from the backend. The share page keeps
its visible form; it never used catalog text.

## Consequences

- Positive: one catalog set, one translation path,
  no drift between copies.
- Positive: the API contract is language-neutral.
  A raw internal cause no longer reaches the wire
  in an error message.
- Negative: the contract changes in five places.
  The generated client regenerates, and every
  consumer updates in the same change.
- Neutral: seed names and piece titles are data,
  not translations. They stay as stored.
