// Type test, checked by `tsc`: a popover opened against an anchor has no trigger to close it
// with, so it must hear its closes or it would stay open.
import { Popover } from '../Popover/Popover';

const close = (isOpen: boolean) => void isOpen;

export const typed = [
  <Popover label="Detail" anchor="spot" isOpen onOpenChange={close} content="Three changes" />,
  <Popover label="Detail" content="Three changes"><text>Open</text></Popover>,
  // @ts-expect-error -- anchored, nothing would close it
  <Popover label="Detail" anchor="spot" isOpen content="Three changes" />,
];
