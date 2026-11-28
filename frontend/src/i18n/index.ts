// Tiny typed i18n (Appendix F): t(key, args) with {name} placeholders, Intl formatting.
import { create } from 'zustand'
import { en } from './en'
import { de } from './de'

export type Key = keyof typeof en
export type Lang = 'en' | 'de'

const dicts: Record<Lang, Record<Key, string>> = { en, de }

const initial = (): Lang => {
  const saved = typeof localStorage !== 'undefined' ? localStorage.getItem('vienna.lang') : null
  if (saved === 'en' || saved === 'de') return saved
  return typeof navigator !== 'undefined' && navigator.language.toLowerCase().startsWith('de') ? 'de' : 'en'
}

interface LangState {
  lang: Lang
  setLang: (l: Lang) => void
}

export const useLang = create<LangState>((set) => ({
  lang: initial(),
  setLang: (lang) => {
    localStorage.setItem('vienna.lang', lang)
    document.documentElement.lang = lang
    set({ lang })
  },
}))

if (typeof document !== 'undefined') document.documentElement.lang = useLang.getState().lang

export function t(key: Key, args?: Record<string, string | number>, lang: Lang = useLang.getState().lang): string {
  let s = dicts[lang][key] ?? en[key] ?? key
  if (args) for (const [k, v] of Object.entries(args)) s = s.split(`{${k}}`).join(String(v))
  return s
}

/** Re-renders on language change and returns a bound `t`. */
export function useT(): (key: Key, args?: Record<string, string | number>) => string {
  const lang = useLang((s) => s.lang)
  return (key, args) => t(key, args, lang)
}

export const isKey = (k: string): k is Key => k in en

const locales: Record<Lang, string> = { en: 'en-GB', de: 'de-AT' }
const nf = new Map<string, Intl.NumberFormat>()
function fmt(lang: Lang, opts: Intl.NumberFormatOptions): Intl.NumberFormat {
  const k = lang + JSON.stringify(opts)
  let f = nf.get(k)
  if (!f) {
    f = new Intl.NumberFormat(locales[lang], opts)
    nf.set(k, f)
  }
  return f
}

export const num = (v: number, digits = 0, lang: Lang = useLang.getState().lang): string =>
  fmt(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(v)

export const eur = (v: number, digits = 0, lang: Lang = useLang.getState().lang): string =>
  fmt(lang, { style: 'currency', currency: 'EUR', minimumFractionDigits: digits, maximumFractionDigits: digits }).format(v)

export const pct = (v: number, lang: Lang = useLang.getState().lang): string =>
  fmt(lang, { style: 'percent', maximumFractionDigits: 1, signDisplay: 'always' }).format(v)
