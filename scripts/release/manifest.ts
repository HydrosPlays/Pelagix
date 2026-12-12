/**
 * latest.json, the manifest the installed app's updater reads (src-tauri/src/updates/manifest.rs):
 * the version, release notes, publication date, and for Windows the setup exe's address on GitHub
 * with its minisign signature. It is uploaded as an asset of the release, so that
 * https://github.com/<repo>/releases/latest/download/latest.json always leads to the newest one.
 */

/** The keys the updater looks under: `{os}-{arch}-{bundle}` for an app the NSIS setup installed, then `{os}-{arch}`. */
export const PLATFORMS = ['windows-x86_64', 'windows-x86_64-nsis'] as const

export interface ManifestPlatform {
  signature: string
  url: string
}

export interface ReleaseManifest {
  version: string
  notes: string
  pub_date: string
  platforms: Record<(typeof PLATFORMS)[number], ManifestPlatform>
}

export interface ManifestInput {
  version: string
  /** Markdown. Shown only when GitHub's release notes cannot be had. */
  notes: string
  pubDate: Date
  /** The content of the .sig file the bundler wrote next to the setup exe. */
  signature: string
  /** Where the setup exe can be downloaded. */
  url: string
}

const VERSION = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/

/** What the files of a release are called: the same names as the Electron releases had. */
export function artifactNames(product: string, version: string): { setup: string; portable: string } {
  const base = product.replace(/\s+/g, '-')
  return { setup: `${base}-${version}-setup.exe`, portable: `${base}-${version}-portable.exe` }
}

/** The name Tauri's NSIS bundler gives the setup exe (target/release/bundle/nsis). */
export function bundlerSetupName(productName: string, version: string): string {
  return `${productName}_${version}_x64-setup.exe`
}

/** The address of a file attached to the release tagged v<version>. */
export function githubAssetUrl(repo: string, version: string, file: string): string {
  if (!/^[A-Za-z0-9-]+\/[A-Za-z0-9._-]+$/.test(repo)) throw new Error(`not a repository: ${repo}`)
  return `https://github.com/${repo}/releases/download/v${encodeURIComponent(version)}/${encodeURIComponent(file)}`
}

/** The notes latest.json gets unless the release is given its own: a pointer to the release page. */
export function defaultNotes(repo: string, version: string): string {
  return `See https://github.com/${repo}/releases/tag/v${version} for what is new in Pelagix ${version}.`
}

/** RFC 3339 in UTC, whole seconds. */
export function formatPubDate(date: Date): string {
  return date.toISOString().replace(/\.\d{3}Z$/, 'Z')
}

export function releaseManifest(input: ManifestInput): ReleaseManifest {
  if (!VERSION.test(input.version)) throw new Error(`not a version: ${input.version}`)
  const signature = input.signature.trim()
  if (!Buffer.from(signature, 'base64').toString('utf8').startsWith('untrusted comment:')) throw new Error('the signature is not the content of a .sig file')
  if (!/^https?:\/\//.test(input.url)) throw new Error(`not a download address: ${input.url}`)
  const platform: ManifestPlatform = { signature, url: input.url }
  return {
    version: input.version,
    notes: input.notes,
    pub_date: formatPubDate(input.pubDate),
    platforms: { 'windows-x86_64': platform, 'windows-x86_64-nsis': { ...platform } }
  }
}

/** The file as written: two-space JSON and a final newline. */
export function manifestText(manifest: ReleaseManifest): string {
  return `${JSON.stringify(manifest, null, 2)}\n`
}
