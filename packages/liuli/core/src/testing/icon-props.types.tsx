// Type test, checked by `tsc`: an icon prop takes a name from the set, never a node or free text, so
// a misspelt name fails to compile instead of drawing nothing or the word.
import { Badge } from '../Badge/Badge';
import { Button } from '../Button/Button';
import { Details } from '../Details/Details';
import { IconButton } from '../IconButton/IconButton';
import { Item } from '../Item/Item';
import { Menu } from '../Menu/Menu';
import { Popover } from '../Popover/Popover';
import { TextInput } from '../TextInput/TextInput';
import { Token } from '../Token/Token';

const none = () => {};
const word: string = 'search';
const node = <vector aria-hidden paths={[]} viewBox={[0, 0, 24, 24]} />;

export const named = [
  <Badge label="Paid" icon="success" />,
  <Button label="Send" startIcon="send" endIcon="chevron-end" onClick={none} />,
  <Details label="More" icon="info"><text>Body</text></Details>,
  <Menu label="Actions" items={[{ label: 'Delete', icon: 'delete', onClick: none }, { label: 'Move', icon: 'folder', items: [{ label: 'Inbox', onClick: none }] }, { type: 'checkbox', label: 'Shared', icon: 'share', value: false, onChange: none }]}><IconButton label="Actions" icon="more" /></Menu>,
  <IconButton label="Close" icon="close" onClick={none} />,
  <Item label="Inbox" startIcon="mail" />,
  <Popover label="Filters" content={<text>Panel</text>}><Button label="Filters" startIcon="filter" /></Popover>,
  <TextInput label="Name" value="" onChange={none} startIcon="user" />,
  <Token label="Design" startIcon="tag" />,
];

export const refused = [
  // @ts-expect-error free text, which could be any word
  <Badge label="Paid" icon={word} />,
  // @ts-expect-error a node where a name belongs
  <Badge label="Paid" icon={node} />,
  // @ts-expect-error
  <Menu label="Actions" items={[{ label: 'Delete', icon: node, onClick: none }]}><text>Actions</text></Menu>,
  // @ts-expect-error
  <Menu label="Actions" items={[{ label: 'Move', icon: word, items: [] }]}><text>Actions</text></Menu>,
  // @ts-expect-error
  <TextInput label="Name" value="" onChange={none} startIcon={node} />,
  // @ts-expect-error
  <TextInput label="Name" value="" onChange={none} startIcon={word} />,
];
