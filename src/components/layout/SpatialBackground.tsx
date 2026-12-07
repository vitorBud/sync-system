export function SpatialBackground() {
  return <div className="spatial-background" aria-hidden="true">
    <svg viewBox="0 0 1440 900" preserveAspectRatio="none" focusable="false">
      <defs>
        <linearGradient id="wave-top" x1="0" y1="0" x2="0.75" y2="1">
          <stop stopColor="#65478a" stopOpacity=".49" />
          <stop offset=".36" stopColor="#44317c" stopOpacity=".18" />
          <stop offset="1" stopColor="#10152c" stopOpacity="0" />
        </linearGradient>
        <linearGradient id="wave-left" x1="0" y1="0" x2="0.66" y2="1">
          <stop stopColor="#4369b5" stopOpacity=".54" />
          <stop offset=".34" stopColor="#263e78" stopOpacity=".34" />
          <stop offset="1" stopColor="#131a32" stopOpacity="0" />
        </linearGradient>
        <linearGradient id="wave-right" x1="1" y1="0" x2="0.24" y2="1">
          <stop stopColor="#68529e" stopOpacity=".58" />
          <stop offset=".42" stopColor="#3f326d" stopOpacity=".39" />
          <stop offset="1" stopColor="#151a32" stopOpacity="0" />
        </linearGradient>
        <linearGradient id="wave-low" x1="0" y1="0.35" x2="1" y2="0.7">
          <stop stopColor="#6f8ace" stopOpacity=".32" />
          <stop offset=".45" stopColor="#303856" stopOpacity=".13" />
          <stop offset="1" stopColor="#8b77c9" stopOpacity=".38" />
        </linearGradient>
        <linearGradient id="wave-edge" x1="0" y1="0" x2="1" y2="0">
          <stop stopColor="#a2b7ff" stopOpacity="0" />
          <stop offset=".15" stopColor="#8daaff" stopOpacity=".37" />
          <stop offset=".48" stopColor="#9487d9" stopOpacity=".03" />
          <stop offset=".79" stopColor="#b9aff5" stopOpacity=".38" />
          <stop offset="1" stopColor="#a2b7ff" stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d="M0 0H566C384 52 333 166 232 256 139 341 64 352 0 399Z" fill="url(#wave-top)" />
      <path d="M0 0H387C209 61 125 169 0 228Z" fill="url(#wave-top)" opacity=".45" />
      <path d="M0 639C184 657 200 808 542 887L775 900H0Z" fill="url(#wave-left)" />
      <path d="M1440 452C1253 545 1276 718 1126 809 1000 881 865 895 737 900H1440Z" fill="url(#wave-right)" />
      <path d="M0 732C213 778 305 854 574 867 948 885 1120 690 1440 674V900H0Z" fill="url(#wave-low)" />
      <path d="M0 639C184 657 200 808 542 887M737 900C934 890 1048 831 1140 774 1264 698 1341 703 1440 674" fill="none"
        stroke="url(#wave-edge)" strokeWidth="1" vectorEffect="non-scaling-stroke" />
    </svg>
  </div>;
}
