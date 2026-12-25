// ESLint 9 flat config for ClipMaster-Rust (React 19 + TypeScript + Vite).
//
// Layers, in order:
//   1. Global ignores (build output, native crate, coverage, deps).
//   2. ESLint's recommended JS rules (fast, dependency-free baseline).
//   3. typescript-eslint's recommended rules (non type-checked: keeps `lint`
//      fast and independent of a full program build).
//   4. React hooks + react-refresh rules for TS/TSX source.
//   5. eslint-config-prettier last so it can disable every stylistic rule
//      that would fight the formatter.
//
// `pnpm lint` must stay fast (<30s); that is why the type-checked preset is
// intentionally not used here — `pnpm typecheck` already covers type errors.
import js from '@eslint/js'
import globals from 'globals'
import tseslint from 'typescript-eslint'
import reactHooks from 'eslint-plugin-react-hooks'
import reactRefresh from 'eslint-plugin-react-refresh'
import prettier from 'eslint-config-prettier/flat'

export default tseslint.config(
  {
    ignores: [
      'dist/**',
      'coverage/**',
      'node_modules/**',
      'src-tauri/**',
      'public/**',
      '*.config.js',
      '*.config.ts',
      'scripts/**',
    ],
  },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ['src/**/*.{ts,tsx}', 'e2e/**/*.{ts,tsx}'],
    languageOptions: {
      ecmaVersion: 2022,
      sourceType: 'module',
      globals: {
        ...globals.browser,
        ...globals.node,
      },
    },
    plugins: {
      'react-hooks': reactHooks,
      'react-refresh': reactRefresh,
    },
    rules: {
      // Classic React hooks rules (the stable pair the Vite React template
      // ships). eslint-plugin-react-hooks v7 also bundles the React Compiler
      // rule set (e.g. set-state-in-effect, purity); those are opt-in and flag
      // legitimate external-state-sync patterns in this app, so they are left
      // out to keep the gate meaningful instead of noisy.
      'react-hooks/rules-of-hooks': 'error',
      'react-hooks/exhaustive-deps': 'warn',
      'react-refresh/only-export-components': ['warn', { allowConstantExport: true }],
    },
  },
  prettier,
)
