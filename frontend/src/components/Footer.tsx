// Thin footer: demo notice, contact and imprint (contact/imprint from server env).
import { useStore } from '../store/store'
import { useT } from '../i18n'

export function Footer() {
  const tr = useT()
  const about = useStore((s) => s.about)
  const name = about?.author_name
  const email = about?.contact_email
  return (
    <footer
      className="col-span-2 flex h-[20px] items-center gap-1.5 border-t px-3 text-[10.5px]"
      style={{ borderColor: 'var(--line)', background: 'var(--bg)', color: 'var(--muted)' }}
      data-testid="footer"
    >
      <span>{tr('footer_demo')}</span>
      {name && (
        <span>
          {tr('footer_contact', { name })}
          {email && (
            <>
              {' ('}
              <a href={`mailto:${email}`} className="underline hover:text-[#94A3B8]">{email}</a>
              {')'}
            </>
          )}
        </span>
      )}
      {about?.imprint_url && (
        <>
          <span>·</span>
          <a href={about.imprint_url} rel="noopener" className="underline hover:text-[#94A3B8]" data-testid="footer-imprint">
            {tr('about_imprint')}
          </a>
        </>
      )}
    </footer>
  )
}
