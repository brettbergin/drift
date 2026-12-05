// Pages, made by joining strings.
import ejs from 'ejs';

function page(body: string): string {
  return ejs.render('<p>' + body + '</p>');
}

export { page as show };
