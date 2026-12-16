/**
 * @license
 * SPDX-License-Identifier: Apache-2.0
 *
 * Punto de entrada web minimalista ("Hello World") solicitado para mantener
 * el entorno de previsualización web ligero mientras el juego móvil (.apk)
 * reside en /android, /rust_core y /scripts.
 */

export default function App() {
  return (
    <main className="min-h-screen flex items-center justify-center bg-slate-950 text-slate-100">
      <h1 className="text-3xl font-semibold tracking-tight">Hello World</h1>
    </main>
  );
}
