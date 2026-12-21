// Fundo do SYNC: azul-marinho profundo, aurora fria que deriva devagar, linhas de fluxo e granulação fina.
// A deriva é só CSS (transform) e para em movimento Reduzido e com a janela oculta.
export function SpatialBackground() {
  return <div className="spatial-background" aria-hidden="true">
    <div className="spatial-aurora" />
    <svg className="spatial-flow" viewBox="0 0 1440 900" preserveAspectRatio="none" focusable="false">
      <defs>
        <linearGradient id="flow-a" x1="0" y1="0" x2="1" y2="0">
          <stop stopColor="#8fd0ef" stopOpacity="0" />
          <stop offset=".22" stopColor="#8fd0ef" stopOpacity=".34" />
          <stop offset=".55" stopColor="#6fcfc4" stopOpacity=".08" />
          <stop offset=".84" stopColor="#8fd0ef" stopOpacity=".26" />
          <stop offset="1" stopColor="#8fd0ef" stopOpacity="0" />
        </linearGradient>
        <linearGradient id="flow-b" x1="0" y1="0" x2="1" y2="0">
          <stop stopColor="#6fcfc4" stopOpacity="0" />
          <stop offset=".3" stopColor="#6fcfc4" stopOpacity=".2" />
          <stop offset=".7" stopColor="#8fd0ef" stopOpacity=".16" />
          <stop offset="1" stopColor="#8fd0ef" stopOpacity="0" />
        </linearGradient>
        <linearGradient id="flow-fill" x1="0" y1="0" x2="0" y2="1">
          <stop stopColor="#123448" stopOpacity=".38" />
          <stop offset="1" stopColor="#050b12" stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d="M0 742C240 690 402 812 650 790 902 768 1060 652 1440 700V900H0Z" fill="url(#flow-fill)" />
      <path d="M0 742C240 690 402 812 650 790 902 768 1060 652 1440 700" fill="none" stroke="url(#flow-a)"
        strokeWidth="1" vectorEffect="non-scaling-stroke" />
      <path d="M0 790C260 760 420 852 700 832 960 814 1120 728 1440 752" fill="none" stroke="url(#flow-b)"
        strokeWidth="1" vectorEffect="non-scaling-stroke" />
      <path d="M0 160C300 118 520 210 820 170 1080 136 1260 70 1440 96" fill="none" stroke="url(#flow-b)"
        strokeWidth="1" vectorEffect="non-scaling-stroke" opacity=".55" />
    </svg>
  </div>;
}
