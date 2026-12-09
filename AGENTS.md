# Scope

Added code is a liability. Less code is usually better. Every addition must justify its maintenance and complexity cost.

Implement only what the stated requirements need. Do not add features, abstractions, guarantees, or configuration 
"for completeness" or hypothetical future use. Every addition must solve a concrete, current requirement. 
If its necessity is unclear, ask before implementing. Prefer the smallest correct solution.

Code has a contract, which is a set of guarantees and invariants. We should document and rely on the contract, not
obscure it with additional checks, that contradict the contract.

# Comments

Do not use semicolons in comments. Keep comments clear and precise, and minimal.

# Naming

- Naming is important. Prefer concrete, descriptive names that explain what something represents or protects.
- Describe what a type represents in plain language before proposing its name. Derive the name from that description, using its concrete terms rather than substituting conventional labels. Check every meaningful word in the proposed name against the description. If it is absent, revise the name, not the description to justify it.
- Do not use "extent" in names or explanations. Use concrete, descriptive terms such as "disk region" or "cached byte range" instead.
- Do not use "bounded" in names. It doesn't mean anything.
- Use `chunk` for a 1-MiB disk chunk, not `unit` or `block`. Use `page` for a 4-KiB metadata page. Payload chunks are not organized into pages. Payload is plain bytes in 4-KiB-aligned disk byte ranges; metadata chunks contain 4-KiB pages.
- Do not call this guard a "lease" or "pin". It has no expiration and is unrelated to Rust's `Pin`. It does not imply a global lock or serialized reads.
