/**
 * The Hop Count logo, flat: a record with the from-color and the to-color on
 * it and two arrows going round. With a sign, the label shows it: the number
 * of hops, or a question mark when there is no path. The spinning 3D logo
 * (ticket 11) falls back to this one.
 */
export function RecordLogo({ sign }: { sign?: string }) {
  const grooves = [45.5, 42, 38.5, 35, 27.5, 24, 20.5]
  const tilt = 'rotate(20) scale(.97 .87) translate(-50 -50)'
  return (
    <svg aria-hidden viewBox="0 0 100 100" width="100%" height="100%" className="block">
      <g transform={`translate(49.2 51.2) ${tilt}`}>
        <circle cx="50" cy="50" r="49" fill="#55524e" />
      </g>
      <g transform={`translate(50 48.8) ${tilt}`}>
        <circle cx="50" cy="50" r="49" fill="#2b2a28" />
        {grooves.map((r) => (
          <circle key={r} cx="50" cy="50" r={r} fill="none" stroke="#0d0d0d" strokeWidth="0.9" />
        ))}
        <circle cx="50" cy="20.5" r="15.5" fill="#2b2a28" />
        <circle cx="50" cy="79.5" r="15.5" fill="#2b2a28" />
        <g fill="none" stroke="#e8e7e4" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M65.6 22.9A31.25 31.25 0 0 1 68.8 75.0M69.4 70.4L68.8 75.0L73.4 75.0" />
          <path d="M34.4 77.1A31.25 31.25 0 0 1 31.2 25.0M30.6 29.6L31.2 25.0L26.6 25.0" />
        </g>
        <g fill="#ffffff" fillOpacity="0.035">
          <path d="M50 50L79.2 11.3A48.5 48.5 0 0 1 94.6 31.0z" />
          <path d="M50 50L83.1 14.5A48.5 48.5 0 0 1 92.4 26.5z" />
          <path d="M50 50L20.8 88.7A48.5 48.5 0 0 1 5.4 69.0z" />
          <path d="M50 50L16.9 85.5A48.5 48.5 0 0 1 7.6 73.5z" />
        </g>
        <circle cx="50" cy="20.5" r="13" fill="#ffb224" />
        <circle cx="50" cy="79.5" r="13" fill="#ff4632" />
        <circle cx="50" cy="50" r="13" fill="#e8e7e4" />
        {sign ? (
          <text
            x="50"
            y="56.7"
            textAnchor="middle"
            transform="rotate(-20 50 50)"
            fontFamily="Archivo Black, Arial, sans-serif"
            fontSize={sign.length > 1 ? 400 / 22 / sign.length : 18.8}
            fill="#0d0d0d"
          >
            {sign}
          </text>
        ) : (
          <circle cx="50" cy="50" r="2" fill="#0d0d0d" />
        )}
      </g>
    </svg>
  )
}
