import { definePage, type } from '@lingxia/logic';
export default definePage({
  params: type<{ rows?: string }>(),
  data: { rows: 20 },
  setup(page) {
    return {
      onLoad({ rows: requested }) {
        const rows = Number(requested);
        if (Number.isFinite(rows) && rows > 0) page.update(d => { d.rows = Math.min(rows, 400); });
      },
    };
  },
});
