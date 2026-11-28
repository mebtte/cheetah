import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'

function luminance(hex: string) {
  const digits = hex.slice(1)
  const color = digits.length === 3 ? digits.replace(/./g, '$&$&') : digits
  // Convert sRGB channels to linear light before calculating WCAG relative luminance.
  const [red, green, blue] = [0, 2, 4].map((start) => {
    const value = Number.parseInt(color.slice(start, start + 2), 16) / 255
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue
}

test('production assets include the mascot and usable light and dark theme colors', async () => {
  const result = await build({
    root: fileURLToPath(new URL('..', import.meta.url)),
    logLevel: 'silent',
    build: { write: false },
  })
  const bundles = Array.isArray(result) ? result : [result]
  const assets = bundles.flatMap((bundle) => 'output' in bundle ? bundle.output : [])
    .filter((item) => item.type === 'asset')
  assert.ok(assets.some((item) => /^assets\/cheetah-mascot-[\w-]+\.png$/.test(item.fileName)))
  const index = assets.find((item) => item.fileName === 'index.html')
  // The favicon must resolve under a configured URL prefix.
  assert.match(String(index?.source), /<link rel="icon" type="image\/png" sizes="64x64" href="\.\/cheetah-tab-icon\.png">/)
  const favicon = await readFile(new URL('../public/cheetah-tab-icon.png', import.meta.url))
  // The PNG's IHDR chunk stores width and height starting at byte 16.
  assert.equal(favicon.toString('ascii', 12, 16), 'IHDR')
  assert.equal(favicon.readUInt32BE(16), 64)
  assert.equal(favicon.readUInt32BE(20), 64)

  const css = assets.filter((item) => item.fileName.endsWith('.css'))
    .map((item) => String(item.source))
    .join('\n')
  assert.ok(css, 'The production build must emit a stylesheet')

  const light = /\.cheetah\s*\{([^{}]+)\}/.exec(css)?.[1]
  const dark = /@media\s*\(\s*prefers-color-scheme\s*:\s*dark\s*\)\s*\{\s*\.cheetah\s*\{([^{}]+)\}/.exec(css)?.[1]
  assert.ok(light && dark, 'The optimized stylesheet must include both palettes')

  function hexColor(rule: string, token: string) {
    const value = rule.split(';').find((declaration) => declaration.trim().startsWith(token + ':'))
      ?.split(':')[1].trim()
    // Each token must substitute a single color after optimization.
    assert.ok(value && /^#(?:[\da-f]{3}|[\da-f]{6})$/i.test(value), token)
    return value
  }

  for (const token of ['--cheetah-page', '--cheetah-signal']) {
    assert.notEqual(hexColor(light, token), hexColor(dark, token))
  }

  for (const [name, rule] of [['light', light], ['dark', dark]]) {
    for (const [text, background] of [
      ['text', 'page'],
      ['text', 'glow'],
      ['text', 'panel'],
      ['subtle', 'page'],
      ['subtle', 'glow'],
      ['subtle', 'panel'],
      ['signal', 'page'],
      ['signal', 'glow'],
      ['signal', 'panel'],
      ['signal', 'tint'],
      ['on-action', 'action-fill'],
    ]) {
      const foreground = luminance(hexColor(rule, `--cheetah-${text}`))
      const surface = luminance(hexColor(rule, `--cheetah-${background}`))
      const ratio = (Math.max(foreground, surface) + 0.05) / (Math.min(foreground, surface) + 0.05)
      assert.ok(ratio >= 4.5, `${name} ${text} on ${background}: ${ratio.toFixed(2)}:1`)
    }
  }
})
