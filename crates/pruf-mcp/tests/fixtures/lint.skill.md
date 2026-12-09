---
name: lint-fix
description: Fix lint and formatting problems with eslint and prettier. Use when the user asks to lint, format or fix style.
version: 1.0.0
triggers:
  - lint
  - format
  - fix style
  - prettier
  - eslint
tools:
  - Bash
  - Read
  - Write
---

# Lint and Format Fixer

Automatically detect and fix linting and formatting issues across your project. Supports multiple languages and linting tools.

## Usage

Run on the entire project:

```
/lint-fix
```

Run on a specific file or directory:

```
/lint-fix src/components/
```

## Supported Tools

| Tool       | Languages        | Auto-detected |
|------------|-----------------|---------------|
| ESLint     | JS, TS, JSX, TSX | Yes          |
| Prettier   | JS, TS, CSS, MD  | Yes          |
| Rustfmt    | Rust             | Yes          |
| Black      | Python           | Yes          |
| gofmt      | Go               | Yes          |

## How It Works

1. Scans the project for configuration files (`.eslintrc`, `.prettierrc`, `rustfmt.toml`, etc.)
2. Identifies which linters apply to the changed files
3. Runs each linter in fix mode
4. Reports what was changed

## Examples

### Fix all JavaScript files

```
/lint-fix --lang js
```

### Dry run (show what would change)

```
/lint-fix --dry-run
```

Output:

```
Found 12 issues in 4 files:
  src/index.ts: 3 formatting issues (prettier)
  src/utils.ts: 5 lint errors (eslint)
  src/App.tsx: 2 formatting issues (prettier)
  src/hooks/useAuth.ts: 2 lint errors (eslint)

Run without --dry-run to fix automatically.
```

## Notes

- Will not modify files outside the project root
- Respects ignore files (`.eslintignore`, `.prettierignore`)
- Creates no backup files; relies on git for undo
