// A link opens nothing in place, so `expanded` is refused beside `to`.
import { Button } from '../Button/Button';
import { IconButton } from '../IconButton/IconButton';

export const cases = [
  <Button label="Filters" expanded={false} onClick={() => {}} />,
  <IconButton label="Details" icon="chevron-down" expanded onClick={() => {}} />,
  // @ts-expect-error
  <Button label="Orders" expanded to={{ page: 'orders' }} />,
  // @ts-expect-error
  <IconButton label="Orders" icon="chevron-end" expanded to={{ page: 'orders' }} />,
];
