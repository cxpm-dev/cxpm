# Put cxpm first: /usr/bin/cxpm is libxpm's unrelated XPM tool.
case ":$PATH:" in
  *:/opt/cxpm/bin:*) ;;
  *) export PATH="/opt/cxpm/bin:$PATH" ;;
esac
