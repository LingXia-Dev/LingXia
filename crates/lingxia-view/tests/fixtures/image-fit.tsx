// One landscape image in wide and tall boxes: cover, contain and fill, round and square. A row of
// pictures shrinks only with min-w-0: an image is no narrower than its picture at its height.
export function render() {
  const fits = ['object-cover', 'object-contain', 'object-fill'];
  return (
    <page className="bg-canvas p-4 gap-3">
      <view className="grid grid-cols-2 gap-3">
        {fits.map(fit => <image key={fit} src="image.png" alt="" className={`h-20 w-full rounded-xl bg-surface-sunken ${fit}`} />)}
      </view>
      <view className="flex-row gap-3">
        {fits.map(fit => <image key={fit} src="image.png" alt="" className={`grow min-w-0 h-32 rounded-lg bg-surface-sunken ${fit}`} />)}
      </view>
      <image src="image.png" alt="" className="w-16 h-16 rounded-full object-cover" />
    </page>
  );
}
